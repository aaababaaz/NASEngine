//! NAS 解析器。
//!
//! v1.3: 使用 Token 流作为输入。

use crate::ast::{AssignOp, ComparisonOp, ConditionExpr, Path, PathSegment, Statement, Value, Spanned as AstSpanned};
use crate::token::{Token, Span};
use crate::lexer::lex;
use chumsky::{prelude::*, extra, input::{Stream, ValueInput, MapExtra}};
use std::borrow::Cow;
use crate::error::{NasError, ConstraintViolation, Evidence, Context, Location};
use ariadne::Source;

pub struct NasParser;

impl NasParser {
    pub fn new() -> Self {
        Self
    }

    pub fn parse<'a>(&self, input: &'a str) -> std::result::Result<Vec<AstSpanned<Statement<'a>>>, NasError> {
        parse(input)
    }
}

pub fn parse<'a>(input: &'a str) -> std::result::Result<Vec<AstSpanned<Statement<'a>>>, NasError> {
    let tokens = lex(input)?;
    let len = input.len();
    let eoi = SimpleSpan::new(len, len);

    let stream = make_token_stream(tokens, eoi);

    let result = parser().parse(stream);

    result.into_result().map_err(|errs| {
        let source = Source::from(input);
        let violations = errs.into_iter().map(|e| {
            let span = e.span();
            let (line_idx, col_idx) = source.get_offset_line(span.start).map(|(_, l, c)| (l, c)).unwrap_or((0, 0));

            // Extract the source line content safely
            let source_line = input.lines().nth(line_idx).map(|s| s.to_string());

            // Map Chumsky expected tokens to Evidence
            let expected_desc = e.expected().map(|p| format!("{:?}", p)).collect::<Vec<_>>().join(", ");
            let found_desc = e.found().map(|t| t.to_string()).unwrap_or_else(|| "EndOfInput".to_string());

            ConstraintViolation {
                expected: Evidence::Token(expected_desc),
                found: Evidence::Token(found_desc),
                context: Context::Parsing("Syntax Error".to_string()),
                location: Location { line: line_idx + 1, column: col_idx + 1, offset: span.start },
                source_line,
                current_context: None,
            }
        }).collect();
        NasError { violations }
    })
}

// Export for testing
pub fn make_token_stream<'a>(
    tokens: Vec<(Token<'a>, Span)>,
    eoi: Span,
) -> impl ValueInput<'a, Token = Token<'a>, Span = Span> {
    Stream::from_iter(tokens.into_iter()).map(eoi, |(t, s)| (t, s))
}

// Export for testing
pub fn statements_parser<'a, I>() -> impl Parser<'a, I, Vec<AstSpanned<Statement<'a>>>, ParseErr<'a>> + Clone
where
    I: Input<'a, Token = Token<'a>, Span = Span> + ValueInput<'a>,
{
    parser()
}

type ParseErr<'a> = extra::Err<Rich<'a, Token<'a>, Span>>;

fn parser<'a, I>() -> impl Parser<'a, I, Vec<AstSpanned<Statement<'a>>>, ParseErr<'a>> + Clone
where
    I: Input<'a, Token = Token<'a>, Span = Span> + ValueInput<'a>,
{
    let assign_op = choice((
        just(Token::AddAssign).to(AssignOp::AddAssign),
        just(Token::SubAssign).to(AssignOp::SubAssign),
        just(Token::Assign).to(AssignOp::Assign),
    ));

    recursive(|stmt| {
        let assignment = path_parser_internal()
            .then(assign_op)
            .then(value_parser())
            .map(|((path, op), value)| Statement::Assignment {
                path,
                op,
                value,
                comment: None,
            });

        let block = path_parser_internal()
            .then_ignore(just(Token::Colon))
            .then_ignore(select! { Token::Comment(_) => () }.or_not()) // Allow inline comment after colon
            .then_ignore(just(Token::Newline).repeated())
            .then_ignore(select! { Token::Indent(_) => () })
            .then(stmt.clone().repeated().collect())
            .then_ignore(select! { Token::Dedent(_) => () })
            .map(|(path, statements)| Statement::Block {
                path,
                statements,
                comment: None,
            });

        let comment_stmt = select! { Token::Comment(c) => c.to_string() }
            .map(Statement::Comment);

        // Allow standalone newlines (empty lines) as no-op
        let empty_line = just::<Token<'a>, I, ParseErr<'a>>(Token::Newline).ignored().map(|_| Statement::Comment("".to_string()));

        let stmt_terminator = just(Token::Newline).repeated().at_least(1);

        let assignment_full = assignment
            .map_with(|val, e| AstSpanned::new(val, e.span()))
            .then(select! { Token::Comment(c) => c.to_string() }.or_not())
            .then_ignore(stmt_terminator.clone())
            .map(|(mut stmt, comment)| {
                if let Some(c) = comment {
                    if let Statement::Assignment { ref mut comment, .. } = &mut stmt.value {
                        *comment = Some(c);
                    }
                }
                stmt
            });

        let comment_full = comment_stmt
            .map_with(|val, e| AstSpanned::new(val, e.span()))
            .then_ignore(stmt_terminator.clone());

        // Block does NOT require Newline terminator, but optionally accepts them
        let block_full = block
            .map_with(|val, e| AstSpanned::new(val, e.span()))
            .then_ignore(just(Token::Newline).repeated());

        choice((
            assignment_full,
            block_full,
            comment_full,
            empty_line.map_with(|val, e| AstSpanned::new(val, e.span())),
        ))
    })
    .repeated()
    .collect::<Vec<_>>()
    // Filter out dummy empty lines
    .map(|stmts| stmts.into_iter().filter(|s| match &s.value {
        Statement::Comment(c) if c.is_empty() => false,
        _ => true,
    }).collect())
    // Require strict end of input to catch errors
    .then_ignore(just(Token::Eof))
}

// Condition Parser
fn condition_expr_parser<'a, I>() -> impl Parser<'a, I, ConditionExpr<'a>, ParseErr<'a>> + Clone
where
    I: Input<'a, Token = Token<'a>, Span = Span> + ValueInput<'a>,
{
    recursive(|_cond| {
        let field = select! { Token::Ident(s) => s };
        let op = choice((
            just(Token::EqEq).to(ComparisonOp::Eq),
            just(Token::Assign).to(ComparisonOp::Eq), // Allow = for equality in condition
            just(Token::Ne).to(ComparisonOp::Ne),
            just(Token::Gt).to(ComparisonOp::Gt),
            just(Token::Lt).to(ComparisonOp::Lt),
            just(Token::Ge).to(ComparisonOp::Ge),
            just(Token::Le).to(ComparisonOp::Le),
        ));
        let value = value_parser(); // recursive value parser

        let comparison = field
            .then(op)
            .then(value)
            .map(|((field, op), value)| ConditionExpr::Comparison { field, op, value })
            .boxed();

        let atom = comparison; // Parentheses support skipped for now as per plan

        // Logic AND/OR. AND has higher precedence.
        // atom AND atom OR atom

        let and_op = just(Token::And);
        let or_op = just(Token::Or);

        let product = atom.clone()
            .foldl(and_op.ignore_then(atom).repeated(), |lhs, rhs| ConditionExpr::And(Box::new(lhs), Box::new(rhs)));

        let sum = product.clone()
            .foldl(or_op.ignore_then(product).repeated(), |lhs, rhs| ConditionExpr::Or(Box::new(lhs), Box::new(rhs)));

        sum
    })
}

// Path Parser
fn path_segment_parser<'a, I>() -> impl Parser<'a, I, AstSpanned<PathSegment<'a>>, ParseErr<'a>> + Clone
where
    I: Input<'a, Token = Token<'a>, Span = Span> + ValueInput<'a>,
{
    let index = select! { Token::Num(s) => s }.try_map(|s, span| {
        s.parse::<usize>().map_err(|_| Rich::custom(span, "Invalid index"))
    }).map(PathSegment::Index).boxed();

    let str_seg = select! { Token::Str(s) => s }.map(PathSegment::Quoted).boxed();

    let token_any_valid = select! {
        Token::Ident(s) => s,
        Token::Num(s) => Cow::Owned(s),
        Token::Plus => Cow::Borrowed("+"),
        Token::Minus => Cow::Borrowed("-")
    }.map_with(|s, e| (s, e.span()));

    let token_non_num = select! {
        Token::Ident(s) => s,
        Token::Plus => Cow::Borrowed("+"),
        Token::Minus => Cow::Borrowed("-")
    }.map_with(|s, e| (s, e.span()));

    let token_num = select! { Token::Num(s) => Cow::Owned(s) }.map_with(|s, e| (s, e.span()));

    let complex_1 = token_non_num.then(token_any_valid.repeated().collect::<Vec<_>>())
        .map(|(head, tail)| {
            let mut vec: Vec<(Cow<str>, Span)> = vec![head];
            vec.extend(tail);
            vec
        });

    let complex_2 = token_num.then(token_any_valid.repeated().at_least(1).collect::<Vec<_>>())
        .map(|(head, tail)| {
            let mut vec: Vec<(Cow<str>, Span)> = vec![head];
            vec.extend(tail);
            vec
        });

    let ident_complex = complex_1.or(complex_2)
        .map(|parts| {
            let mut s = String::new();
            for (i, (part, span)) in parts.iter().enumerate() {
                if i > 0 {
                    let prev_end = parts[i-1].1.end;
                    if span.start > prev_end {
                        s.push(' ');
                    }
                }
                s.push_str(part);
            }
            PathSegment::Ident(Cow::Owned(s))
        })
        .boxed();

    let bracket_cond = just(Token::LBracket)
        .ignore_then(condition_expr_parser())
        .then_ignore(just(Token::RBracket))
        .map(PathSegment::Condition)
        .boxed();

    choice((
        index,
        bracket_cond,
        ident_complex,
        str_seg,
    ))
    .map_with(|val, e: &mut MapExtra<'a, '_, I, ParseErr<'a>>| AstSpanned::new(val, e.span()))
}

fn path_parser_internal<'a, I>() -> impl Parser<'a, I, AstSpanned<Path<'a>>, ParseErr<'a>> + Clone
where
    I: Input<'a, Token = Token<'a>, Span = Span> + ValueInput<'a>,
{
    let segment = path_segment_parser();

    let dot = just(Token::Dot);
    let bracket_index = just(Token::LBracket)
        .ignore_then(select! { Token::Num(s) => s }.try_map(|s, span| s.parse::<usize>().map_err(|_| Rich::custom(span, "Index must be integer"))))
        .then_ignore(just(Token::RBracket))
        .map(PathSegment::Index)
        .map_with(|val, e| AstSpanned::new(val, e.span()));

    let bracket_key = just(Token::LBracket)
        .ignore_then(select! { Token::Str(s) => s })
        .then_ignore(just(Token::RBracket))
        .map(PathSegment::Bracketed)
        .map_with(|val, e| AstSpanned::new(val, e.span()));

    let bracket_cond = just(Token::LBracket)
        .ignore_then(condition_expr_parser())
        .then_ignore(just(Token::RBracket))
        .map(PathSegment::Condition)
        .map_with(|val, e| AstSpanned::new(val, e.span()));

    let component = choice((
        bracket_index,
        bracket_key,
        bracket_cond,
        dot.clone().ignore_then(segment.clone())
    ));

    let absolute = dot.or_not().map(|d: Option<Token>| d.is_some());

    absolute.then(segment).then(component.repeated().collect::<Vec<_>>())
        .map(|((abs, head), tail)| {
            let mut segments = vec![head];
            segments.extend(tail);
            Path {
                absolute: abs,
                segments,
            }
        })
        .map_with(|val, e| AstSpanned::new(val, e.span()))
}

fn value_parser<'a, I>() -> impl Parser<'a, I, AstSpanned<Value<'a>>, ParseErr<'a>> + Clone
where
    I: Input<'a, Token = Token<'a>, Span = Span> + ValueInput<'a>,
{
    recursive(|value| {
        let val_null = just(Token::Null).to(Value::Null);
        let val_bool = select! { Token::Bool(b) => Value::Bool(b) };
        let val_num = select! { Token::Num(s) => s }.try_map(|s, span| {
            s.parse::<f64>().map(Value::Number).map_err(|_| Rich::custom(span, "Invalid number"))
        });

        let val_neg_num = just(Token::Minus).ignore_then(select! { Token::Num(s) => s })
            .try_map(|s, span| {
                s.parse::<f64>().map(|n| Value::Number(-n)).map_err(|_| Rich::custom(span, "Invalid number"))
            });

        let val_str = select! { Token::Str(s) => Value::String(s) };
        // Allow unquoted identifiers as strings in table cells or specific contexts
        let val_ident = select! { Token::Ident(s) => Value::String(s) };

        let array = value.clone()
            .separated_by(just(Token::Comma))
            .allow_trailing()
            .collect()
            .delimited_by(just(Token::LBracket), just(Token::RBracket))
            .map(Value::Array);

        let object_field = select! { Token::Str(s) => s }
            .then_ignore(just(Token::Colon))
            .then(value.clone());

        let object = object_field
            .separated_by(just(Token::Comma))
            .allow_trailing()
            .collect()
            .delimited_by(just(Token::LBrace), just(Token::RBrace))
            .map(Value::Object);

        // Table parser
        let table_fields = select! { Token::Ident(s) => s }.or(select! { Token::Str(s) => s })
            .separated_by(just(Token::Comma))
            .collect::<Vec<_>>()
            .delimited_by(just(Token::LBrace), just(Token::RBrace));

        let table_row = value.clone()
            .separated_by(just(Token::Comma))
            .collect::<Vec<_>>();

        let table_rows = table_row
            .separated_by(just(Token::SemiColon))
            .allow_trailing()
            .collect::<Vec<_>>()
            .delimited_by(just(Token::LBracket), just(Token::RBracket));

        let table = just(Token::AtTable)
            .ignore_then(table_fields)
            .then_ignore(just(Token::Colon))
            .then(table_rows)
            .map(|(fields, rows)| Value::Table { fields, rows });

        choice((
            val_null,
            val_bool,
            val_neg_num,
            val_num,
            val_str,
            val_ident,
            array,
            object,
            table
        ))
        .map_with(|val, e| AstSpanned::new(val, e.span()))
    })
}

// --- Helpers for Testing ---

pub fn quoted_path_parser<'a>() -> impl Parser<'a, &'a str, AstSpanned<PathSegment<'a>>, extra::Err<Rich<'a, char>>> + Clone {
    chumsky::primitive::custom::<_, _, _, extra::Err<Rich<'a, char>>>(|_inp| {
        Err(Rich::custom(SimpleSpan::new(0,0), "Use full parser for testing"))
    })
}

pub fn test_parse_path<'a>(input: &'a str) -> Result<AstSpanned<Path<'a>>, String> {
    let tokens = lex(input).map_err(|e| format!("{:?}", e))?;
    let len = input.len();
    let stream = Stream::from_iter(tokens.into_iter()).map(SimpleSpan::new(len, len), |(t, s)| (t, s));
    path_parser_internal()
        .then_ignore(any().repeated()) // Helper still lazy
        .parse(stream).into_result().map_err(|e| format!("{:?}", e))
}

pub fn test_parse_value<'a>(input: &'a str) -> Result<AstSpanned<Value<'a>>, String> {
    let tokens = lex(input).map_err(|e| format!("{:?}", e))?;
    let len = input.len();
    let stream = Stream::from_iter(tokens.into_iter()).map(SimpleSpan::new(len, len), |(t, s)| (t, s));
    value_parser()
        .then_ignore(any().repeated())
        .parse(stream).into_result().map_err(|e| format!("{:?}", e))
}

pub fn test_parse_segment<'a>(input: &'a str) -> Result<AstSpanned<PathSegment<'a>>, String> {
    let tokens = lex(input).map_err(|e| format!("{:?}", e))?;
    let len = input.len();
    let stream = Stream::from_iter(tokens.into_iter()).map(SimpleSpan::new(len, len), |(t, s)| (t, s));
    path_segment_parser()
        .then_ignore(any().repeated())
        .parse(stream).into_result().map_err(|e| format!("{:?}", e))
}
