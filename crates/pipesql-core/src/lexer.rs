//! Spanned SQL + pipe operator (`|>`) lexer.

use crate::ast::{Position, Span};
use crate::error::ParseError;

/// Lexer token variants with exact source text and span tracking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    /// Pipe operator `|>`
    Pipe,
    /// Unquoted keyword or identifier
    Word(String),
    /// Double-quoted identifier `"..."`
    QuotedIdent(String),
    /// Backtick-quoted identifier `` `...` ``
    BacktickIdent(String),
    /// Single-quoted string literal `'...'`
    StringLit(String),
    /// Numeric literal (int, decimal, or scientific notation)
    NumberLit(String),
    /// Multi- or single-character operator (`||`, `!=`, `<>`, `<=`, `>=`, `::`, `->`, `->>`, `=>`, `+`, `-`, `/`, `%`, `<`, `>`, etc.)
    Operator(String),
    /// `(`
    LParen,
    /// `)`
    RParen,
    /// `[`
    LBracket,
    /// `]`
    RBracket,
    /// `,`
    Comma,
    /// `;`
    Semicolon,
    /// `.`
    Dot,
    /// `*`
    Star,
    /// `=`
    Eq,
    /// `-- ...` single-line comment (raw text including `--`)
    LineComment(String),
    /// `/* ... */` block comment (raw text including delimiters)
    BlockComment(String),
}

impl TokenKind {
    pub fn is_comment(&self) -> bool {
        matches!(self, TokenKind::LineComment(_) | TokenKind::BlockComment(_))
    }

    pub fn display_text(&self) -> &str {
        match self {
            TokenKind::Pipe => "|>",
            TokenKind::Word(s)
            | TokenKind::QuotedIdent(s)
            | TokenKind::BacktickIdent(s)
            | TokenKind::StringLit(s)
            | TokenKind::NumberLit(s)
            | TokenKind::Operator(s)
            | TokenKind::LineComment(s)
            | TokenKind::BlockComment(s) => s.as_str(),
            TokenKind::LParen => "(",
            TokenKind::RParen => ")",
            TokenKind::LBracket => "[",
            TokenKind::RBracket => "]",
            TokenKind::Comma => ",",
            TokenKind::Semicolon => ";",
            TokenKind::Dot => ".",
            TokenKind::Star => "*",
            TokenKind::Eq => "=",
        }
    }
}

/// Spanned token produced by [`tokenize`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

struct Scanner<'a> {
    input: &'a str,
    bytes: &'a [u8],
    offset: usize,
    line: usize,
    column: usize,
}

impl<'a> Scanner<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            input,
            bytes: input.as_bytes(),
            offset: 0,
            line: 1,
            column: 1,
        }
    }

    fn pos(&self) -> Position {
        Position {
            line: self.line,
            column: self.column,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.offset).copied()
    }

    fn peek_next(&self) -> Option<u8> {
        self.bytes.get(self.offset + 1).copied()
    }

    fn peek_at(&self, delta: usize) -> Option<u8> {
        self.bytes.get(self.offset + delta).copied()
    }

    fn advance_char(&mut self) -> Option<char> {
        let ch = self.input[self.offset..].chars().next()?;
        self.offset += ch.len_utf8();
        if ch == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(ch)
    }

    fn advance_bytes(&mut self, count: usize) {
        for _ in 0..count {
            let _ = self.advance_char();
        }
    }

    fn is_eof(&self) -> bool {
        self.offset >= self.bytes.len()
    }
}

/// Tokenize SQL Pipe Syntax source into spanned tokens.
pub fn tokenize(input: &str) -> Result<Vec<Token>, ParseError> {
    let mut s = Scanner::new(input);
    let mut tokens = Vec::new();

    while !s.is_eof() {
        let Some(b) = s.peek() else {
            break;
        };

        if b.is_ascii_whitespace() {
            s.advance_char();
            continue;
        }

        let start = s.offset;
        let start_pos = s.pos();

        // Line comment: -- ...
        if b == b'-' && s.peek_next() == Some(b'-') {
            while let Some(c) = s.peek() {
                if c == b'\n' {
                    break;
                }
                s.advance_char();
            }
            let end = s.offset;
            tokens.push(Token {
                kind: TokenKind::LineComment(input[start..end].to_string()),
                span: Span::new(start, end, start_pos, s.pos()),
            });
            continue;
        }

        // Block comment: /* ... */
        if b == b'/' && s.peek_next() == Some(b'*') {
            s.advance_bytes(2);
            let mut closed = false;
            while !s.is_eof() {
                if s.peek() == Some(b'*') && s.peek_next() == Some(b'/') {
                    s.advance_bytes(2);
                    closed = true;
                    break;
                }
                s.advance_char();
            }
            if !closed {
                return Err(ParseError::UnterminatedComment {
                    src: input.to_string(),
                    span: Span::new(start, s.offset, start_pos, s.pos()).to_source_span(),
                });
            }
            let end = s.offset;
            tokens.push(Token {
                kind: TokenKind::BlockComment(input[start..end].to_string()),
                span: Span::new(start, end, start_pos, s.pos()),
            });
            continue;
        }

        // Pipe operator: |>
        if b == b'|' && s.peek_next() == Some(b'>') {
            s.advance_bytes(2);
            tokens.push(Token {
                kind: TokenKind::Pipe,
                span: Span::new(start, s.offset, start_pos, s.pos()),
            });
            continue;
        }

        // Single-quoted string literal: '...' with '' escape
        if b == b'\'' {
            s.advance_char();
            let mut closed = false;
            while let Some(c) = s.peek() {
                if c == b'\'' {
                    s.advance_char();
                    if s.peek() == Some(b'\'') {
                        s.advance_char();
                        continue;
                    }
                    closed = true;
                    break;
                }
                s.advance_char();
            }
            if !closed {
                return Err(ParseError::UnterminatedString {
                    src: input.to_string(),
                    span: Span::new(start, s.offset, start_pos, s.pos()).to_source_span(),
                });
            }
            let end = s.offset;
            tokens.push(Token {
                kind: TokenKind::StringLit(input[start..end].to_string()),
                span: Span::new(start, end, start_pos, s.pos()),
            });
            continue;
        }

        // Double-quoted identifier: "..." with "" escape
        if b == b'"' {
            s.advance_char();
            let mut closed = false;
            while let Some(c) = s.peek() {
                if c == b'"' {
                    s.advance_char();
                    if s.peek() == Some(b'"') {
                        s.advance_char();
                        continue;
                    }
                    closed = true;
                    break;
                }
                s.advance_char();
            }
            if !closed {
                return Err(ParseError::UnterminatedIdent {
                    src: input.to_string(),
                    span: Span::new(start, s.offset, start_pos, s.pos()).to_source_span(),
                });
            }
            let end = s.offset;
            tokens.push(Token {
                kind: TokenKind::QuotedIdent(input[start..end].to_string()),
                span: Span::new(start, end, start_pos, s.pos()),
            });
            continue;
        }

        // Backtick-quoted identifier: `...` with `` escape
        if b == b'`' {
            s.advance_char();
            let mut closed = false;
            while let Some(c) = s.peek() {
                if c == b'`' {
                    s.advance_char();
                    if s.peek() == Some(b'`') {
                        s.advance_char();
                        continue;
                    }
                    closed = true;
                    break;
                }
                s.advance_char();
            }
            if !closed {
                return Err(ParseError::UnterminatedIdent {
                    src: input.to_string(),
                    span: Span::new(start, s.offset, start_pos, s.pos()).to_source_span(),
                });
            }
            let end = s.offset;
            tokens.push(Token {
                kind: TokenKind::BacktickIdent(input[start..end].to_string()),
                span: Span::new(start, end, start_pos, s.pos()),
            });
            continue;
        }

        // Numeric literal: digits, or '.' followed by digits
        if b.is_ascii_digit() || (b == b'.' && s.peek_next().is_some_and(|n| n.is_ascii_digit())) {
            if b == b'.' {
                s.advance_char();
                while s.peek().is_some_and(|c| c.is_ascii_digit()) {
                    s.advance_char();
                }
            } else {
                while s.peek().is_some_and(|c| c.is_ascii_digit()) {
                    s.advance_char();
                }
                if s.peek() == Some(b'.') && s.peek_next().is_some_and(|c| c.is_ascii_digit()) {
                    s.advance_char();
                    while s.peek().is_some_and(|c| c.is_ascii_digit()) {
                        s.advance_char();
                    }
                }
            }
            // Optional scientific exponent e.g. 1e-5, 2.5E+3
            if matches!(s.peek(), Some(b'e' | b'E')) {
                let exp_has_digits = match s.peek_next() {
                    Some(b'+' | b'-') => s.peek_at(2).is_some_and(|c| c.is_ascii_digit()),
                    Some(c) => c.is_ascii_digit(),
                    None => false,
                };
                if exp_has_digits {
                    s.advance_char();
                    if matches!(s.peek(), Some(b'+' | b'-')) {
                        s.advance_char();
                    }
                    while s.peek().is_some_and(|c| c.is_ascii_digit()) {
                        s.advance_char();
                    }
                }
            }
            let end = s.offset;
            tokens.push(Token {
                kind: TokenKind::NumberLit(input[start..end].to_string()),
                span: Span::new(start, end, start_pos, s.pos()),
            });
            continue;
        }

        // Word: identifier or keyword
        if b.is_ascii_alphabetic() || b == b'_' {
            while s
                .peek()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'$')
            {
                s.advance_char();
            }
            let end = s.offset;
            tokens.push(Token {
                kind: TokenKind::Word(input[start..end].to_string()),
                span: Span::new(start, end, start_pos, s.pos()),
            });
            continue;
        }

        // Multi-character operators
        if let Some(op) = match (b, s.peek_next(), s.peek_at(2)) {
            (b'-', Some(b'>'), Some(b'>')) => Some("->>"),
            (b'|', Some(b'|'), _) => Some("||"),
            (b'!', Some(b'='), _) => Some("!="),
            (b'<', Some(b'>'), _) => Some("<>"),
            (b'<', Some(b'='), _) => Some("<="),
            (b'>', Some(b'='), _) => Some(">="),
            (b':', Some(b':'), _) => Some("::"),
            (b'-', Some(b'>'), _) => Some("->"),
            (b'=', Some(b'>'), _) => Some("=>"),
            _ => None,
        } {
            s.advance_bytes(op.len());
            tokens.push(Token {
                kind: TokenKind::Operator(op.to_string()),
                span: Span::new(start, s.offset, start_pos, s.pos()),
            });
            continue;
        }

        // Single-character delimiters & operators
        let kind = match b {
            b'(' => {
                s.advance_char();
                TokenKind::LParen
            }
            b')' => {
                s.advance_char();
                TokenKind::RParen
            }
            b'[' => {
                s.advance_char();
                TokenKind::LBracket
            }
            b']' => {
                s.advance_char();
                TokenKind::RBracket
            }
            b',' => {
                s.advance_char();
                TokenKind::Comma
            }
            b';' => {
                s.advance_char();
                TokenKind::Semicolon
            }
            b'.' => {
                s.advance_char();
                TokenKind::Dot
            }
            b'*' => {
                s.advance_char();
                TokenKind::Star
            }
            b'=' => {
                s.advance_char();
                TokenKind::Eq
            }
            _ => {
                let ch = s.advance_char().unwrap_or(' ');
                TokenKind::Operator(ch.to_string())
            }
        };

        tokens.push(Token {
            kind,
            span: Span::new(start, s.offset, start_pos, s.pos()),
        });
    }

    if !tokens.iter().any(|t| !t.kind.is_comment()) {
        return Err(ParseError::EmptyInput);
    }

    Ok(tokens)
}
