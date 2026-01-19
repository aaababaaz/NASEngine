//! NAS 词法分析器 (Lexer)。
//! 处理文本输入，生成 Token 流，并处理缩进逻辑。

use chumsky::prelude::*;
// use crate::token::{Token, Span}; // Removed to avoid conflict
use chumsky::text::Char;
use std::borrow::Cow;
use crate::error::{NasError, ConstraintViolation, Evidence, Context, Location};
use ariadne::Source;

// Re-export Token for convenience
pub use crate::token::{Token, Span};

// 原始 Token，包含空白和换行，用于后续缩进处理
#[derive(Clone, Debug)]
enum RawToken<'a> {
    Token(Token<'a>),
    Whitespace(usize), // count of spaces
    Newline,
    Comment(Cow<'a, str>),
}

type LexerErr<'a> = extra::Err<Rich<'a, char>>;

fn raw_lexer<'a>() -> impl Parser<'a, &'a str, Vec<(RawToken<'a>, Span)>, LexerErr<'a>> {
    let num = text::int(10)
        .then(just('.').then(text::digits(10)).or_not())
        .to_slice()
        .map(|s: &str| RawToken::Token(Token::Num(s.to_string())));

    let escape = just('\\').ignore_then(
        just('\\')
        .or(just('/'))
        .or(just('"'))
        .or(just('\''))
        .or(just('b').to('\x08'))
        .or(just('f').to('\x0C'))
        .or(just('n').to('\n'))
        .or(just('r').to('\r'))
        .or(just('t').to('\t'))
    );

    let string_inner = |quote: char| {
        any()
            .filter(move |c: &char| *c != quote && *c != '\\')
            .or(escape)
            .repeated()
            .collect::<String>()
            .map(Cow::Owned)
    };

    let string = choice((
        string_inner('"').delimited_by(just('"'), just('"')),
        string_inner('\'').delimited_by(just('\''), just('\'')),
    )).map(|s| RawToken::Token(Token::Str(s)));

    let op = choice((
        just("+=").to(RawToken::Token(Token::AddAssign)),
        just("-=").to(RawToken::Token(Token::SubAssign)),
        just("==").to(RawToken::Token(Token::EqEq)),
        just("!=").to(RawToken::Token(Token::Ne)),
        just(">=").to(RawToken::Token(Token::Ge)),
        just("<=").to(RawToken::Token(Token::Le)),
        just("=").to(RawToken::Token(Token::Assign)),
        just("+").to(RawToken::Token(Token::Plus)),
        just("-").to(RawToken::Token(Token::Minus)),
        just(">").to(RawToken::Token(Token::Gt)),
        just("<").to(RawToken::Token(Token::Lt)),
    ));

    let ctrl = choice((
        just('.').to(RawToken::Token(Token::Dot)),
        just(',').to(RawToken::Token(Token::Comma)),
        just(':').to(RawToken::Token(Token::Colon)),
        just(';').to(RawToken::Token(Token::SemiColon)),
        just('[').to(RawToken::Token(Token::LBracket)),
        just(']').to(RawToken::Token(Token::RBracket)),
        just('{').to(RawToken::Token(Token::LBrace)),
        just('}').to(RawToken::Token(Token::RBrace)),
    ));

    let keyword = choice((
        text::keyword("null").to(RawToken::Token(Token::Null)),
        text::keyword("true").to(RawToken::Token(Token::Bool(true))),
        text::keyword("false").to(RawToken::Token(Token::Bool(false))),
        text::keyword("AND").to(RawToken::Token(Token::And)),
        text::keyword("OR").to(RawToken::Token(Token::Or)),
        just("@TABLE").to(RawToken::Token(Token::AtTable)),
    ));

    // Modified ident_char to allow special characters like # and / inside identifiers
    // This supports paths like "NPC角色.神圣#光辉.生命值" or "path//sub"
    // Comments must now be strictly separated by whitespace if they follow an identifier,
    // or start the line/file.
    // The `choice` order below ensures that if we encounter "//" or "#" at the start of a token,
    // it is parsed as a Comment. But if `ident` matches greedily, it consumes them.
    let ident_char = any().filter(|c: &char| {
        !c.is_whitespace() && !matches!(*c, '.' | ',' | ':' | ';' | '[' | ']' | '{' | '}' | '=' | '+' | '-' | '"' | '\'' | '>' | '<' | '@')
    });

    let ident = ident_char.repeated().at_least(1).to_slice()
        .map(|s: &str| RawToken::Token(Token::Ident(Cow::Borrowed(s))));

    let comment_body = none_of("\r\n").repeated().to_slice().map(Cow::Borrowed);
    let comment = choice((just("//"), just("#")))
        .ignore_then(comment_body)
        .map(RawToken::Comment);

    let newline = text::newline().to(RawToken::Newline);

    let whitespace = any().filter(|c: &char| c.is_inline_whitespace())
        .repeated().at_least(1).to_slice()
        .map(|s: &str| RawToken::Whitespace(s.len()));

    choice((
        comment,
        newline,
        whitespace,
        num,
        string,
        op,
        ctrl,
        keyword,
        ident,
    ))
    .map_with(|t, e| (t, e.span()))
    .repeated()
    .collect()
}

// Exported for testing directly
pub fn chumsky_lexer_pipeline<'a>() -> impl Parser<'a, &'a str, Vec<(Token<'a>, Span)>, LexerErr<'a>> {
    raw_lexer().map(|tokens| {
        // This is a simplified version for testing that just strips RawToken wrappers
        // and doesn't do indentation processing. Used by tests that want raw tokens.
        tokens.into_iter().filter_map(|(rt, span)| match rt {
            RawToken::Token(t) => Some((t, span)),
            RawToken::Newline => Some((Token::Newline, span)),
            RawToken::Comment(c) => Some((Token::Comment(c), span)),
            RawToken::Whitespace(_) => None, // Skip whitespace in simplified view
        }).collect()
    })
}

// Expose the raw parser for tests that need it
pub fn lexer<'a>() -> impl Parser<'a, &'a str, Vec<(Token<'a>, Span)>, LexerErr<'a>> {
    chumsky_lexer_pipeline()
}

pub fn lex<'a>(input: &'a str) -> Result<Vec<(Token<'a>, Span)>, NasError> {
    let raw = raw_lexer().parse(input).into_result()
        .map_err(|errs| {
            let source = Source::from(input);
            let violations = errs.into_iter().map(|e| {
                let span = e.span();
                let (line, col) = source.get_offset_line(span.start).map(|(_, l, c)| (l + 1, c + 1)).unwrap_or((0, 0));
                ConstraintViolation {
                    expected: Evidence::Unknown,
                    found: Evidence::Token(e.to_string()),
                    context: Context::Parsing("Lexer".to_string()),
                    location: Location { line, column: col, offset: span.start },
                    source_line: None,
                    current_context: None,
                }
            }).collect();
            NasError { violations }
        })?;

    let mut result = Vec::new();
    let mut indent_stack = vec![0];
    let mut current_line_has_content = false;
    let mut queued_indent: Option<(usize, Span)> = None;

    fn emit_dedents<'a>(stack: &mut Vec<usize>, target_indent: usize, span: Span, out: &mut Vec<(Token<'a>, Span)>) {
        while let Some(&top) = stack.last() {
            if top > target_indent {
                stack.pop();
                let prev = *stack.last().unwrap_or(&0);
                out.push((Token::Dedent(prev), span));
            } else {
                break;
            }
        }
    }

    for (token, span) in raw {
        match token {
            RawToken::Newline => {
                if current_line_has_content {
                    result.push((Token::Newline, span));
                }
                current_line_has_content = false;
                queued_indent = None;
            }
            RawToken::Whitespace(n) => {
                if !current_line_has_content {
                    queued_indent = Some((n, span));
                }
            }
            RawToken::Comment(c) => {
                if !current_line_has_content {
                    let (indent, _) = queued_indent.unwrap_or((0, span));
                    let current_indent = *indent_stack.last().unwrap_or(&0);

                    if indent > current_indent {
                        indent_stack.push(indent);
                        result.push((Token::Indent(indent), span));
                    } else if indent < current_indent {
                        emit_dedents(&mut indent_stack, indent, span, &mut result);
                    }
                    if *indent_stack.last().unwrap_or(&0) != indent {
                         return Err(NasError::single(ConstraintViolation {
                             expected: Evidence::Unknown,
                             found: Evidence::Token("Indent".to_string()),
                             context: Context::Parsing("Indentation".to_string()),
                             location: Location { line: 0, column: 0, offset: span.start },
                             source_line: Some("Inconsistent indentation".to_string()),
                             current_context: None,
                         }));
                    }
                    current_line_has_content = true;
                }
                result.push((Token::Comment(c), span));
            }
            RawToken::Token(t) => {
                if !current_line_has_content {
                    let (indent, _) = queued_indent.unwrap_or((0, span));
                    let current_indent = *indent_stack.last().unwrap_or(&0);

                    if indent > current_indent {
                        indent_stack.push(indent);
                        result.push((Token::Indent(indent), span));
                    } else if indent < current_indent {
                        emit_dedents(&mut indent_stack, indent, span, &mut result);
                    }
                    if *indent_stack.last().unwrap_or(&0) != indent {
                         return Err(NasError::single(ConstraintViolation {
                             expected: Evidence::Unknown,
                             found: Evidence::Token("Indent".to_string()),
                             context: Context::Parsing("Indentation".to_string()),
                             location: Location { line: 0, column: 0, offset: span.start },
                             source_line: Some("Inconsistent indentation".to_string()),
                             current_context: None,
                         }));
                    }
                    current_line_has_content = true;
                }
                result.push((t, span));
            }
        }
    }

    let eof_span = if let Some(last) = result.last() {
        SimpleSpan::new(last.1.end, last.1.end)
    } else {
        SimpleSpan::new(0, 0)
    };

    if let Some((last_tok, _)) = result.last() {
        if *last_tok != Token::Newline && !matches!(last_tok, Token::Dedent(_)) {
             result.push((Token::Newline, eof_span));
        }
    }

    emit_dedents(&mut indent_stack, 0, eof_span, &mut result);
    result.push((Token::Eof, eof_span));

    Ok(result)
}
    