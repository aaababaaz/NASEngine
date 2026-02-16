//! NAS 词法单元定义。

use chumsky::span::SimpleSpan;
use std::borrow::Cow;
use std::fmt;

pub type Span = SimpleSpan;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Token<'a> {
    Null,
    Bool(bool),
    Num(String),
    Str(Cow<'a, str>),
    Ident(Cow<'a, str>),

    // Operators
    Assign,    // =
    AddAssign, // +=
    SubAssign, // -=

    Plus,  // +
    Minus, // -

    // Comparison (NoSQL)
    EqEq, // ==
    Ne,   // !=
    Gt,   // >
    Lt,   // <
    Ge,   // >=
    Le,   // <=

    // Logic (NoSQL)
    And, // AND
    Or,  // OR

    // Delimiters
    Dot,
    Comma,
    Colon,
    SemiColon, // ;
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    LParen,
    RParen,

    // Keywords
    AtTable, // @TABLE

    // Layout
    Newline,
    Indent(usize),
    Dedent(usize),

    // Meta
    Comment(Cow<'a, str>),
    Eof,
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
            Token::EqEq => write!(f, "=="),
            Token::Ne => write!(f, "!="),
            Token::Gt => write!(f, ">"),
            Token::Lt => write!(f, "<"),
            Token::Ge => write!(f, ">="),
            Token::Le => write!(f, "<="),
            Token::And => write!(f, "AND"),
            Token::Or => write!(f, "OR"),
            Token::Dot => write!(f, "."),
            Token::Comma => write!(f, ","),
            Token::Colon => write!(f, ":"),
            Token::SemiColon => write!(f, ";"),
            Token::LBracket => write!(f, "["),
            Token::RBracket => write!(f, "]"),
            Token::LBrace => write!(f, "{{"),
            Token::RBrace => write!(f, "}}"),
            Token::LParen => write!(f, "("),
            Token::RParen => write!(f, ")"),
            Token::AtTable => write!(f, "@TABLE"),
            Token::Newline => write!(f, "\\n"),
            Token::Indent(n) => write!(f, "<INDENT {}>", n),
            Token::Dedent(n) => write!(f, "<DEDENT {}>", n),
            Token::Comment(c) => write!(f, "// {}", c),
            Token::Eof => write!(f, "EOF"),
            Token::Error(c) => write!(f, "Error({})", c),
        }
    }
}
