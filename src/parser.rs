//! NAS 解析器。

use crate::ast::{
    AssignOp, ComparisonOp, ConditionExpr, Path, PathSegment, Spanned as AstSpanned, Statement,
    Value,
};
use crate::error::{ConstraintViolation, Context, Evidence, Location, NasError};
use crate::lexer::lex;
use crate::token::{Span, Token};
use ariadne::Source;
use chumsky::error::Rich;
use chumsky::input::{Input, MapExtra, Stream, ValueInput};
use chumsky::prelude::*;
use chumsky::primitive::{any, choice, just};
use chumsky::recursive::recursive;
use chumsky::select;
use chumsky::span::SimpleSpan;
use chumsky::Parser;
use std::borrow::Cow;

pub struct NasParser;

impl NasParser {
    pub fn new() -> Self {
        Self
    }

    pub fn parse<'a>(
        &self,
        input: &'a str,
    ) -> std::result::Result<Vec<AstSpanned<Statement<'a>>>, NasError> {
        parse(input)
    }
}

pub fn parse_recovery<'a>(
    input: &'a str,
) -> (Option<Vec<AstSpanned<Statement<'a>>>>, Option<NasError>) {
    let tokens = match lex(input) {
        Ok(t) => t,
        Err(e) => return (None, Some(e)),
    };
    let len = input.len();
    let eoi = SimpleSpan::new(len, len);
    let stream = make_token_stream(tokens, eoi);

    let (stmts, errs) = parser().parse(stream).into_output_errors();

    let nas_error = if errs.is_empty() {
        None
    } else {
        let source = Source::from(input);
        let violations = errs
            .into_iter()
            .map(|e: Rich<'a, Token<'a>, Span>| {
                let span = e.span();
                let (line_idx, col_idx) = source
                    .get_byte_line(span.start)
                    .and_then(|(line_obj, l, c)| {
                        let line_text = source.get_line_text(line_obj)?;
                        let c = line_text[..c.min(line_text.len())].chars().count();
                        Some((l, c))
                    })
                    .unwrap_or((0, 0));

                let source_line = input
                    .lines()
                    .nth(line_idx)
                    .map(|l| l.trim_end_matches('\r').to_string());

                let expected_desc = e
                    .expected()
                    .map(|p| format!("{:?}", p))
                    .collect::<Vec<_>>()
                    .join(", ");
                let found_desc = e
                    .found()
                    .map(|t: &Token<'a>| t.to_string())
                    .unwrap_or_else(|| "EndOfInput".to_string());

                // Friendly diagnostics for common LLM mistakes:
                // - Multi-line `{...}` / `[...]` / `@TABLE{...}: [...]` literals (newlines are hard statement separators)
                // - `//` comments inside literals (the parser only supports statement-level comments)
                let expected_close_delim =
                    expected_desc.contains("RBrace") || expected_desc.contains("RBracket");
                let parsing_msg = match e.found() {
                    Some(Token::Newline) if expected_close_delim => {
                        "Multiline value literal is not supported; `\\n` ends the statement. Use blocks (`path:` + indented assignments) instead of multi-line `{...}` / `[...]` / `@TABLE...`."
                            .to_string()
                    }
                    Some(Token::Comment(_)) if expected_close_delim => {
                        "Comments inside value literals are not supported. Move `// ...` outside `{...}` / `[...]` / `@TABLE...`, or use block syntax."
                            .to_string()
                    }
                    _ => "Statement".to_string(),
                };

                ConstraintViolation {
                    expected: Evidence::Token(expected_desc),
                    found: Evidence::Token(found_desc),
                    context: Context::Parsing(parsing_msg),
                    location: Location {
                        line: line_idx + 1,
                        column: col_idx + 1,
                        offset: span.start,
                    },
                    source_line,
                    current_context: None,
                }
            })
            .collect();
        Some(NasError { violations })
    };

    (stmts, nas_error)
}

pub fn parse<'a>(input: &'a str) -> std::result::Result<Vec<AstSpanned<Statement<'a>>>, NasError> {
    let (stmts, err) = parse_recovery(input);
    if let Some(e) = err {
        Err(e)
    } else {
        Ok(stmts.unwrap_or_default())
    }
}

pub fn make_token_stream<'a>(
    tokens: Vec<(Token<'a>, Span)>,
    eoi: Span,
) -> impl ValueInput<'a, Token = Token<'a>, Span = Span> {
    Stream::from_iter(tokens.into_iter()).map(eoi, |(t, s)| (t, s))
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

    // Structure markers included only for completeness but generally handled by Block logic.
    let indent_token = select! { Token::Indent(_) => Statement::Comment("".to_string()) }
        .map_with(|val, e| AstSpanned::new(val, e.span()));
    let dedent_token = select! { Token::Dedent(_) => Statement::Comment("".to_string()) }
        .map_with(|val, e| AstSpanned::new(val, e.span()));

    let garbage_block_parser = recursive(|g| {
        let safe_token = any()
            .filter(|t| !matches!(t, Token::Indent(_) | Token::Dedent(_)))
            .ignored();
        select! { Token::Indent(_) => () }
            .then(choice((safe_token, g)).repeated())
            .then(select! { Token::Dedent(_) => () })
            .ignored()
    });

    let stmt_inner = recursive(|stmt| {
        let ignorable = choice((
            just(Token::Newline).ignored(),
            select! { Token::Comment(_) => () },
        ));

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
            .then_ignore(ignorable.repeated())
            .then_ignore(select! { Token::Indent(_) => () })
            .then(
                stmt.clone()
                    .recover_with(skip_then_retry_until(
                        any().ignored(),
                        choice((
                            just(Token::Newline).ignored(),
                            select! { Token::Dedent(_) => () }.rewind().ignored(), // Crucial: Peek dedent, don't consume it on skip!
                            just(Token::Eof).ignored(),
                        )),
                    ))
                    .repeated()
                    .collect(),
            )
            .then_ignore(select! { Token::Dedent(_) => () })
            .map(|(path, statements)| Statement::Block {
                path,
                statements,
                comment: None,
            });

        let comment_stmt = select! { Token::Comment(c) => c.to_string() }.map(Statement::Comment);

        // Fix type inference issue with explicit closure annotation or better construction
        let empty_line = just::<Token<'a>, I, ParseErr<'a>>(Token::Newline)
            .ignored()
            .map(|_| Statement::Comment("".to_string()))
            .map_with(|val, e: &mut MapExtra<'a, '_, I, ParseErr<'a>>| {
                AstSpanned::new(val, e.span())
            });

        let stmt_terminator = just(Token::Newline)
            .repeated()
            .at_least(1)
            .or(just(Token::Eof).rewind().ignored());

        let assignment_full = assignment
            .map_with(|val, e| AstSpanned::new(val, e.span()))
            .then(select! { Token::Comment(c) => c.to_string() }.or_not())
            .then_ignore(stmt_terminator.clone())
            .map(|(mut stmt, comment)| {
                if let Some(c) = comment {
                    if let Statement::Assignment {
                        ref mut comment, ..
                    } = &mut stmt.value
                    {
                        *comment = Some(c);
                    }
                }
                stmt
            });

        let comment_full = comment_stmt
            .map_with(|val, e| AstSpanned::new(val, e.span()))
            .then_ignore(stmt_terminator.clone());

        let block_full = block
            .map_with(|val, e| AstSpanned::new(val, e.span()))
            .then_ignore(just(Token::Newline).repeated());

        let garbage_line = any()
            .filter(|t| !matches!(t, Token::Dedent(_) | Token::Indent(_) | Token::Newline))
            .repeated()
            .at_least(1)
            .collect::<Vec<_>>()
            .then_ignore(just(Token::Newline).or(just(Token::Eof)))
            .map_with(
                |tokens: Vec<Token<'a>>, e: &mut MapExtra<'a, '_, I, ParseErr<'a>>| {
                    let text: String = tokens
                        .iter()
                        .map(|t| t.to_string())
                        .collect::<Vec<_>>()
                        .join(" ");
                    let is_key_colon = tokens
                        .last()
                        .map(|t| matches!(t, Token::Colon))
                        .unwrap_or(false);
                    let last_non_comment = tokens
                        .iter()
                        .rev()
                        .find(|t| !matches!(t, Token::Comment(_)));
                    let has_open = tokens
                        .iter()
                        .any(|t| matches!(t, Token::LBrace | Token::LBracket));
                    let has_close = tokens
                        .iter()
                        .any(|t| matches!(t, Token::RBrace | Token::RBracket));
                    let is_possible_multiline_literal = has_open
                        && !has_close
                        && matches!(last_non_comment, Some(Token::LBrace | Token::LBracket));
                    let has_comparison_op = tokens.iter().any(|t| {
                        matches!(
                            t,
                            Token::EqEq | Token::Ne | Token::Gt | Token::Lt | Token::Ge | Token::Le
                        )
                    });
                    let is_possible_path_value_rhs = tokens
                        .iter()
                        .position(|t| matches!(t, Token::Assign))
                        .is_some_and(|eq_pos| {
                            let rhs = tokens.get(eq_pos + 1..).unwrap_or_default();
                            if rhs.is_empty() {
                                return false;
                            }

                            // Only consider cases where RHS starts like a "path-ish" token.
                            // (If RHS starts with '[' / '{' / '@TABLE', it is a literal value.)
                            if !matches!(rhs[0], Token::Ident(_) | Token::Str(_)) {
                                return false;
                            }

                            // A dot or index after the first atom strongly suggests the user tried
                            // to use a path expression on RHS (or an unquoted string containing '.').
                            rhs.iter()
                                .any(|t| matches!(t, Token::Dot | Token::LBracket))
                        });

                    let msg = if is_key_colon {
                        format!("POSSIBLE_EMPTY_BLOCK: {}", text)
                    } else if is_possible_multiline_literal {
                        format!("POSSIBLE_MULTILINE_LITERAL: {}", text)
                    } else if has_comparison_op {
                        format!("POSSIBLE_CONDITION_EXPR_STMT: {}", text)
                    } else if is_possible_path_value_rhs {
                        format!("POSSIBLE_PATH_VALUE_RHS: {}", text)
                    } else {
                        format!("Unrecognized syntax: `{}`.", text)
                    };
                    AstSpanned::new(Statement::ParseError(msg), e.span())
                },
            );

        let garbage_block_stmt = garbage_block_parser.clone().map_with(
            |_, e: &mut MapExtra<'a, '_, I, ParseErr<'a>>| {
                AstSpanned::new(
                    Statement::ParseError("Unexpected indentation block.".to_string()),
                    e.span(),
                )
            },
        );

        choice((
            assignment_full,
            block_full,
            comment_full,
            empty_line,
            garbage_block_stmt,
            garbage_line,
        ))
    });

    // Root parser needs to handle top-level structure markers if they appear, though block parser handles them internally.
    choice((indent_token, dedent_token, stmt_inner))
        .recover_with(skip_then_retry_until(
            any().ignored(),
            just(Token::Newline).ignored(),
        ))
        .repeated()
        .collect::<Vec<_>>()
        .map(|stmts| {
            stmts
                .into_iter()
                .filter(|s| match &s.value {
                    Statement::Comment(c) if c.is_empty() => false,
                    _ => true,
                })
                .collect()
        })
        .then_ignore(just(Token::Eof))
}

// Helpers for testing
pub fn test_parse_path<'a>(input: &'a str) -> Result<AstSpanned<Path<'a>>, String> {
    let tokens = lex(input).map_err(|e| format!("{:?}", e))?;
    let len = input.len();
    let stream = make_token_stream(tokens, SimpleSpan::new(len, len));
    path_parser_internal()
        .then_ignore(any().repeated())
        .parse(stream)
        .into_result()
        .map_err(|e| format!("{:?}", e))
}

pub fn test_parse_value<'a>(input: &'a str) -> Result<AstSpanned<Value<'a>>, String> {
    let tokens = lex(input).map_err(|e| format!("{:?}", e))?;
    let len = input.len();
    let stream = make_token_stream(tokens, SimpleSpan::new(len, len));
    value_parser()
        .then_ignore(any().repeated())
        .parse(stream)
        .into_result()
        .map_err(|e| format!("{:?}", e))
}

pub fn test_parse_segment<'a>(input: &'a str) -> Result<AstSpanned<PathSegment<'a>>, String> {
    let tokens = lex(input).map_err(|e| format!("{:?}", e))?;
    let len = input.len();
    let stream = make_token_stream(tokens, SimpleSpan::new(len, len));
    path_segment_parser()
        .then_ignore(any().repeated())
        .parse(stream)
        .into_result()
        .map_err(|e| format!("{:?}", e))
}

// ... internal parser functions from previous turn (path_segment_parser, condition_expr_parser, path_parser_internal, value_parser) ...
// INCLUDING THEM FULLY TO AVOID "NO ... in parser" errors.

fn condition_expr_parser<'a, I>() -> impl Parser<'a, I, ConditionExpr<'a>, ParseErr<'a>> + Clone
where
    I: Input<'a, Token = Token<'a>, Span = Span> + ValueInput<'a>,
{
    recursive(|expr| {
        let field_seg = select! { Token::Ident(s) => s }.or(select! { Token::Str(s) => s });
        let field = field_seg
            .then(
                just(Token::Dot)
                    .ignore_then(field_seg)
                    .repeated()
                    .collect::<Vec<_>>(),
            )
            .map(|(head, tail)| {
                let mut out = head.to_string();
                for seg in tail {
                    out.push('.');
                    out.push_str(seg.as_ref());
                }
                Cow::Owned(out)
            });
        let op = choice((
            just(Token::Assign).to(ComparisonOp::Eq),
            just(Token::EqEq).to(ComparisonOp::Eq),
            just(Token::Ne).to(ComparisonOp::Ne),
            just(Token::Gt).to(ComparisonOp::Gt),
            just(Token::Lt).to(ComparisonOp::Lt),
            just(Token::Ge).to(ComparisonOp::Ge),
            just(Token::Le).to(ComparisonOp::Le),
        ));
        let value = value_parser();

        let comparison = field
            .then(op)
            .then(value)
            .map(|((field, op), value)| ConditionExpr::Comparison { field, op, value });

        let group = just(Token::LParen)
            .ignore_then(expr.clone())
            .then_ignore(just(Token::RParen));

        let atom = choice((group, comparison));

        let and_op = select! { Token::Ident(s) => s }
            .filter(|s: &Cow<str>| s.eq_ignore_ascii_case("AND") || s.as_ref() == "&&")
            .ignored();
        let or_op = select! { Token::Ident(s) => s }
            .filter(|s: &Cow<str>| s.eq_ignore_ascii_case("OR") || s.as_ref() == "||")
            .ignored();

        let logic_and = atom
            .clone()
            .foldl(and_op.ignore_then(atom).repeated(), |l, r| {
                ConditionExpr::And(Box::new(l), Box::new(r))
            });

        let logic_or = logic_and
            .clone()
            .foldl(or_op.ignore_then(logic_and).repeated(), |l, r| {
                ConditionExpr::Or(Box::new(l), Box::new(r))
            });

        logic_or
    })
}

fn path_segment_parser<'a, I>(
) -> impl Parser<'a, I, AstSpanned<PathSegment<'a>>, ParseErr<'a>> + Clone
where
    I: Input<'a, Token = Token<'a>, Span = Span> + ValueInput<'a>,
{
    let index = select! { Token::Num(s) => s }
        .try_map(|s, span| {
            s.parse::<usize>()
                .map_err(|_| Rich::custom(span, "Invalid index"))
        })
        .map(PathSegment::Index)
        .boxed();

    let str_seg = select! { Token::Str(s) => s }
        .map(PathSegment::Quoted)
        .boxed();

    let token_any_valid = select! {
        Token::Ident(s) => s,
        Token::Num(s) => Cow::Owned(s),
        Token::Plus => Cow::Borrowed("+"),
        Token::Minus => Cow::Borrowed("-")
    }
    .map_with(|s, e| (s, e.span()));

    let token_non_num = select! {
        Token::Ident(s) => s,
        Token::Plus => Cow::Borrowed("+"),
        Token::Minus => Cow::Borrowed("-")
    }
    .map_with(|s, e| (s, e.span()));

    let token_num = select! { Token::Num(s) => Cow::Owned(s) }.map_with(|s, e| (s, e.span()));

    let complex_1 = token_non_num
        .then(token_any_valid.repeated().collect::<Vec<_>>())
        .map(|(head, tail)| {
            let mut vec: Vec<(Cow<str>, Span)> = vec![head];
            vec.extend(tail);
            vec
        });

    let complex_2 = token_num
        .then(token_any_valid.repeated().at_least(1).collect::<Vec<_>>())
        .map(|(head, tail)| {
            let mut vec: Vec<(Cow<str>, Span)> = vec![head];
            vec.extend(tail);
            vec
        });

    let ident_complex = complex_1
        .or(complex_2)
        .map(|parts| {
            let mut s = String::new();
            for (i, (part, span)) in parts.iter().enumerate() {
                if i > 0 {
                    let prev_end = parts[i - 1].1.end;
                    if span.start > prev_end {
                        let gap = span.start - prev_end;
                        for _ in 0..gap {
                            s.push(' ');
                        }
                    }
                }
                s.push_str(part);
            }
            PathSegment::Ident(Cow::Owned(s))
        })
        .boxed();

    choice((index, ident_complex, str_seg))
        .map_with(|val, e: &mut MapExtra<'a, '_, I, ParseErr<'a>>| AstSpanned::new(val, e.span()))
}

fn path_parser_internal<'a, I>() -> impl Parser<'a, I, AstSpanned<Path<'a>>, ParseErr<'a>> + Clone
where
    I: Input<'a, Token = Token<'a>, Span = Span> + ValueInput<'a>,
{
    let segment = path_segment_parser();

    let dot = just(Token::Dot);
    let bracket_index = just(Token::LBracket)
        .ignore_then(select! { Token::Num(s) => s }.try_map(|s, span| {
            s.parse::<usize>()
                .map_err(|_| Rich::custom(span, "Index must be integer"))
        }))
        .then_ignore(just(Token::RBracket))
        .map(PathSegment::Index)
        .map_with(|val, e| AstSpanned::new(val, e.span()));

    let bracket_key = just(Token::LBracket)
        .ignore_then(select! { Token::Str(s) => s })
        .then_ignore(just(Token::RBracket))
        .map(PathSegment::Bracketed)
        .map_with(|val, e| AstSpanned::new(val, e.span()));

    let bracket_condition = just(Token::LBracket)
        .ignore_then(condition_expr_parser())
        .then_ignore(just(Token::RBracket))
        .map(PathSegment::Condition)
        .map_with(|val, e| AstSpanned::new(val, e.span()));

    let component = choice((
        bracket_index,
        bracket_key,
        bracket_condition,
        dot.clone().ignore_then(segment.clone()),
    ));

    let absolute = dot.or_not().map(|d: Option<Token>| d.is_some());

    absolute
        .then(segment)
        .then(component.repeated().collect::<Vec<_>>())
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
            s.parse::<f64>()
                .map(Value::Number)
                .map_err(|_| Rich::custom(span, "Invalid number"))
        });

        let val_neg_num = just(Token::Minus)
            .ignore_then(select! { Token::Num(s) => s })
            .try_map(|s, span| {
                s.parse::<f64>()
                    .map(|n| Value::Number(-n))
                    .map_err(|_| Rich::custom(span, "Invalid number"))
            });

        let val_str = select! { Token::Str(s) => Value::String(s) };
        let val_ident = select! { Token::Ident(s) => Value::String(s) };

        let array = value
            .clone()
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

        let table_fields = select! { Token::Ident(s) => s }
            .or(select! { Token::Str(s) => s })
            .separated_by(just(Token::Comma))
            .collect::<Vec<_>>()
            .delimited_by(just(Token::LBrace), just(Token::RBrace));

        let table_row = value
            .clone()
            .separated_by(just(Token::Comma))
            .at_least(1)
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
            table,
            val_null,
            val_bool,
            val_neg_num,
            val_num,
            val_str,
            val_ident,
            array,
            object,
        ))
        .map_with(|val, e| AstSpanned::new(val, e.span()))
    })
}
