//! NAS 词法单元定义。

use std::borrow::Cow;
use std::fmt;
use chumsky::span::SimpleSpan;

pub type Span = SimpleSpan;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Token<'a> {
    Null,
    Bool(bool),
    Num(String),
    Str(Cow<'a, str>),
    Ident(Cow<'a, str>), // 标识符，包括 "阿棒 大大" 或 "1+1" (在 Lexer 中尽量保留)

    // Operators
    Assign, // =
    AddAssign, // +=
    SubAssign, // -=

    Plus, // +
    Minus, // -

    // Delimiters
    Dot, // .
    Comma, // ,
    Colon, // :
    LBracket, // [
    RBracket, // ]
    LBrace, // {
    RBrace, // }

    // Layout
    Newline,
    Indent,
    Dedent,

    // Meta
    Comment(Cow<'a, str>),
    Error(char),
}

impl<'a> fmt::Display for Token<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Token::Null => write!(f, "null"),
            Token::Bool(b) => write!(f, "{}", b),
            Token::Num(n) => write!(f, "{}", n),
            Token::Str(s) => write!(f, "{:?}", s),
            Token::Ident(s) => write!(f, "{}", s),
            Token::Assign => write!(f, "="),
            Token::AddAssign => write!(f, "+="),
            Token::SubAssign => write!(f, "-="),
            Token::Plus => write!(f, "+"),
            Token::Minus => write!(f, "-"),
            Token::Dot => write!(f, "."),
            Token::Comma => write!(f, ","),
            Token::Colon => write!(f, ":"),
            Token::LBracket => write!(f, "["),
            Token::RBracket => write!(f, "]"),
            Token::LBrace => write!(f, "{{"),
            Token::RBrace => write!(f, "}}"),
            Token::Newline => write!(f, "\\n"),
            Token::Indent => write!(f, "<INDENT>"),
            Token::Dedent => write!(f, "<DEDENT>"),
            Token::Comment(c) => write!(f, "// {}", c),
            Token::Error(c) => write!(f, "Error({})", c),
        }
    }
}
        