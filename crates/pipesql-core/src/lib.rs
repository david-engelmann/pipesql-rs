//! Core lexer, parser, AST, formatter, validator, rewriter, and multi-dialect lowering for SQL Pipe Syntax (`|>`).

use std::collections::BTreeMap;

pub mod ast;
pub mod error;
pub mod fmt;
pub mod lexer;
pub mod lower;
pub mod parser;
pub mod rewrite;
pub mod validate;

pub use ast::{Dialect, PipeDialect, PipeOp, PipeStage, Query};
pub use error::{CompileError, ParseError};
pub use fmt::{format_queries, format_query, format_script, format_sql};
pub use rewrite::{rewrite_query, rewrite_script, rewrite_sql};
pub use validate::{validate, validate_script};

#[derive(Debug, Clone)]
pub struct CompileOptions {
    pub dialect: Dialect,
    pub source_dialect: PipeDialect,
    pub pretty: bool,
}

impl Default for CompileOptions {
    fn default() -> Self {
        Self {
            dialect: Dialect::DataFusion,
            source_dialect: PipeDialect::Databricks,
            pretty: true,
        }
    }
}

/// Parse a Pipe SQL source string into a typed [`Query`] AST.
///
/// ```
/// let query = pipesql_core::parse("FROM events |> WHERE status = 'DENY'").unwrap();
/// assert_eq!(query.stages.len(), 1);
/// assert_eq!(query.stages[0].op.name(), "WHERE");
/// ```
pub fn parse(input: &str) -> Result<Query, ParseError> {
    let tokens = lexer::tokenize(input)?;
    parser::parse_query(input, &tokens)
}

/// Parse a multi-statement Pipe SQL script separated by `;`.
pub fn parse_script(input: &str) -> Result<Vec<Query>, ParseError> {
    let tokens = lexer::tokenize(input)?;
    parser::parse_script(input, &tokens)
}

/// Parse and validate a Pipe SQL source string against a [`PipeDialect`].
///
/// ```
/// use pipesql_core::{check, PipeDialect};
///
/// assert!(check("FROM events |> SELECT DISTINCT status", PipeDialect::Databricks).is_ok());
/// assert!(check("FROM events |> RENAME a AS b", PipeDialect::Databricks).is_err());
/// assert!(check("FROM events |> RENAME a AS b", PipeDialect::GoogleSql).is_ok());
/// ```
pub fn check(input: &str, dialect: PipeDialect) -> Result<(), CompileError> {
    let query = parse(input)?;
    validate::validate(&query, input, dialect)
}

/// Parse and validate every statement in a multi-statement Pipe SQL script against `dialect`.
pub fn check_script(input: &str, dialect: PipeDialect) -> Result<(), CompileError> {
    let queries = parse_script(input)?;
    validate::validate_script(&queries, input, dialect)
}

/// Parse, validate, and lower a Pipe SQL source string into standard SQL for the chosen dialect.
///
/// ```
/// use pipesql_core::{compile, CompileOptions, Dialect, PipeDialect};
///
/// let sql = compile(
///     "FROM events |> WHERE status = 'DENY' |> DROP ts_epoch",
///     &CompileOptions { dialect: Dialect::DataFusion, source_dialect: PipeDialect::Databricks, pretty: false },
/// ).unwrap();
/// assert!(sql.contains("SELECT * EXCLUDE (ts_epoch)"));
/// ```
pub fn compile(input: &str, opts: &CompileOptions) -> Result<String, CompileError> {
    let schemas = BTreeMap::new();
    compile_with_schemas(input, opts, &schemas)
}

/// Parse, validate, and lower a Pipe SQL source string using optional known table column schemas.
///
/// When `schemas` supplies column lists for referenced tables, DataFusion `|> PIVOT (...)` lowering
/// succeeds even without a preceding explicit `|> SELECT` stage.
pub fn compile_with_schemas(
    input: &str,
    opts: &CompileOptions,
    schemas: &BTreeMap<String, Vec<String>>,
) -> Result<String, CompileError> {
    let query = parse(input)?;
    validate::validate(&query, input, opts.source_dialect)?;
    lower::lower_query_with_schemas(&query, opts, schemas)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_compile_options_target_datafusion_and_databricks() {
        let opts = CompileOptions::default();
        assert_eq!(opts.dialect, Dialect::DataFusion);
        assert_eq!(opts.source_dialect, PipeDialect::Databricks);
        assert!(opts.pretty);
    }
}
