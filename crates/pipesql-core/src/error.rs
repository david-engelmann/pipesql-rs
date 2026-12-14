//! Diagnostic error types backed by `thiserror` and `miette`.

use crate::ast::Span;
use miette::{Diagnostic, SourceSpan};
use thiserror::Error;

/// Lexing and parsing errors with exact source spans for `miette` rendering.
#[derive(Debug, Error, Diagnostic)]
pub enum ParseError {
    #[error("empty SQL input")]
    #[diagnostic(
        code(pipesql::parse::empty_input),
        help("Provide a SQL query starting with FROM, SELECT, or WITH.")
    )]
    EmptyInput,

    #[error("unterminated string literal")]
    #[diagnostic(
        code(pipesql::lex::unterminated_string),
        help("Add a closing single quote `'` before the end of the query.")
    )]
    UnterminatedString {
        #[source_code]
        src: String,
        #[label("string literal starts here")]
        span: SourceSpan,
    },

    #[error("unterminated quoted identifier")]
    #[diagnostic(
        code(pipesql::lex::unterminated_ident),
        help("Close the quoted identifier with a matching quote character.")
    )]
    UnterminatedIdent {
        #[source_code]
        src: String,
        #[label("identifier starts here")]
        span: SourceSpan,
    },

    #[error("unterminated block comment")]
    #[diagnostic(
        code(pipesql::lex::unterminated_comment),
        help("Add a closing `*/` to terminate the block comment.")
    )]
    UnterminatedComment {
        #[source_code]
        src: String,
        #[label("block comment starts here")]
        span: SourceSpan,
    },

    #[error("unexpected token: expected {expected}, found {found}")]
    #[diagnostic(code(pipesql::parse::unexpected_token))]
    UnexpectedToken {
        expected: String,
        found: String,
        #[source_code]
        src: String,
        #[label("expected {expected}")]
        span: SourceSpan,
        #[help]
        help: Option<String>,
    },

    #[error("unknown pipe operator `{operator}`")]
    #[diagnostic(code(pipesql::parse::unknown_operator))]
    UnknownPipeOperator {
        operator: String,
        #[source_code]
        src: String,
        #[label("unsupported pipe operator")]
        span: SourceSpan,
        #[help]
        help: Option<String>,
    },

    #[error("unexpected end of input: expected {expected}")]
    #[diagnostic(code(pipesql::parse::unexpected_eof))]
    UnexpectedEof {
        expected: String,
        #[source_code]
        src: String,
        #[label("input ended while expecting {expected}")]
        span: SourceSpan,
    },

    #[error("invalid pipe SQL syntax: {message}")]
    #[diagnostic(code(pipesql::parse::invalid_syntax))]
    InvalidSyntax {
        message: String,
        #[source_code]
        src: String,
        #[label("here")]
        span: SourceSpan,
        #[help]
        help: Option<String>,
    },
}

impl ParseError {
    pub fn unexpected_token(
        src: &str,
        span: Span,
        expected: impl Into<String>,
        found: impl Into<String>,
        help: Option<String>,
    ) -> Self {
        Self::UnexpectedToken {
            expected: expected.into(),
            found: found.into(),
            src: src.to_string(),
            span: span.to_source_span(),
            help,
        }
    }

    pub fn unexpected_eof(src: &str, span: Span, expected: impl Into<String>) -> Self {
        Self::UnexpectedEof {
            expected: expected.into(),
            src: src.to_string(),
            span: span.to_source_span(),
        }
    }

    pub fn invalid_syntax(
        src: &str,
        span: Span,
        message: impl Into<String>,
        help: Option<String>,
    ) -> Self {
        Self::InvalidSyntax {
            message: message.into(),
            src: src.to_string(),
            span: span.to_source_span(),
            help,
        }
    }

    pub fn unknown_operator(src: &str, span: Span, operator: impl Into<String>) -> Self {
        let op = operator.into();
        let suggestion = match op.to_ascii_uppercase().as_str() {
            "FILTER" => Some("Use `|> WHERE <predicate>` to filter rows.".to_string()),
            "GROUP" => Some("Use `|> AGGREGATE <aggs> GROUP BY <cols>` to group and aggregate rows.".to_string()),
            "SORT" => Some("Use `|> ORDER BY <expr> [ASC|DESC]` to sort rows.".to_string()),
            "PROJECT" => Some("Use `|> SELECT <exprs>` to project columns.".to_string()),
            "MUTATE" | "WITH_COLUMN" | "ADD" => Some("Use `|> EXTEND <expr> AS <col>` to append columns.".to_string()),
            "REPLACE" | "UPDATE" => Some("Use `|> SET <col> = <expr>` to overwrite existing columns.".to_string()),
            "TAKE" | "HEAD" => Some("Use `|> LIMIT <n>` to limit output rows.".to_string()),
            _ => Some("Supported operators: WHERE, SELECT, EXTEND, SET, DROP, RENAME, AS, AGGREGATE, ORDER BY, LIMIT, OFFSET, DISTINCT, JOIN, UNION, INTERSECT, EXCEPT, WINDOW, TABLESAMPLE, CALL, PIVOT, UNPIVOT.".to_string()),
        };
        Self::UnknownPipeOperator {
            operator: op,
            src: src.to_string(),
            span: span.to_source_span(),
            help: suggestion,
        }
    }
}

/// Compilation errors covering lexing, parsing, and dialect lowering.
#[derive(Debug, Error, Diagnostic)]
pub enum CompileError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Parse(#[from] ParseError),

    #[error("lowering error: {message}")]
    #[diagnostic(code(pipesql::lower::error))]
    Lowering {
        message: String,
        #[source_code]
        src: Option<String>,
        #[label("cannot lower this construct")]
        span: Option<SourceSpan>,
    },

    #[error("operator `{operator}` is not supported in `{dialect}` pipe dialect")]
    #[diagnostic(code(pipesql::validate::unsupported_in_dialect))]
    UnsupportedInDialect {
        operator: String,
        dialect: String,
        #[source_code]
        src: String,
        #[label("not supported in `{dialect}`")]
        span: SourceSpan,
        #[help]
        help: Option<String>,
    },
}

impl CompileError {
    pub fn lowering(message: impl Into<String>) -> Self {
        Self::Lowering {
            message: message.into(),
            src: None,
            span: None,
        }
    }

    pub fn lowering_spanned(message: impl Into<String>, src: &str, span: Span) -> Self {
        Self::Lowering {
            message: message.into(),
            src: Some(src.to_string()),
            span: Some(span.to_source_span()),
        }
    }

    pub fn unsupported_in_dialect(
        operator: impl Into<String>,
        dialect: impl Into<String>,
        src: &str,
        span: Span,
        help: impl Into<String>,
    ) -> Self {
        Self::UnsupportedInDialect {
            operator: operator.into(),
            dialect: dialect.into(),
            src: src.to_string(),
            span: span.to_source_span(),
            help: Some(help.into()),
        }
    }
}
