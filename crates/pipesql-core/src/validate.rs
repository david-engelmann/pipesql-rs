//! Dialect-aware semantic validation for Pipe SQL (`databricks` vs `googlesql`).

use crate::ast::{ExprPart, PipeDialect, PipeOp, Query, QueryBase, SqlExpr, TableSource};
use crate::error::CompileError;

/// Validate a parsed [`Query`] against `dialect` (`Databricks` or `GoogleSql`).
pub fn validate(query: &Query, input: &str, dialect: PipeDialect) -> Result<(), CompileError> {
    if dialect == PipeDialect::GoogleSql {
        return Ok(());
    }
    validate_query_databricks(query, input)
}

/// Validate every parsed [`Query`] in a script against `dialect`.
pub fn validate_script(
    queries: &[Query],
    input: &str,
    dialect: PipeDialect,
) -> Result<(), CompileError> {
    if dialect == PipeDialect::GoogleSql {
        return Ok(());
    }
    for q in queries {
        validate_query_databricks(q, input)?;
    }
    Ok(())
}

fn validate_query_databricks(query: &Query, input: &str) -> Result<(), CompileError> {
    for cte in &query.ctes {
        validate_query_databricks(&cte.query, input)?;
    }

    match &query.base {
        QueryBase::From(from) => {
            validate_table_source(&from.source, input)?;
            for join in &from.joins {
                validate_table_source(&join.target, input)?;
            }
        }
        QueryBase::Select(expr) | QueryBase::Values(expr) => {
            validate_expr(expr, input)?;
        }
        QueryBase::Subquery { query: sub, .. } => {
            validate_query_databricks(sub, input)?;
        }
    }

    for stage in &query.stages {
        match &stage.op {
            PipeOp::Distinct => {
                return Err(CompileError::unsupported_in_dialect(
                    "|> DISTINCT",
                    "databricks",
                    input,
                    stage.span,
                    "Use `|> SELECT DISTINCT *` or `|> AGGREGATE GROUP BY ...` in Databricks SQL, or pass `--dialect googlesql`.",
                ));
            }
            PipeOp::Rename { .. } => {
                return Err(CompileError::unsupported_in_dialect(
                    "|> RENAME",
                    "databricks",
                    input,
                    stage.span,
                    "Use `|> SELECT ... AS ...` or `|> EXTEND <old> AS <new> |> DROP <old>` in Databricks SQL, or pass `--dialect googlesql`.",
                ));
            }
            PipeOp::Window { .. } => {
                return Err(CompileError::unsupported_in_dialect(
                    "|> WINDOW",
                    "databricks",
                    input,
                    stage.span,
                    "Use `|> EXTEND <window_fn> OVER (...) AS <alias>` in Databricks SQL, or pass `--dialect googlesql`.",
                ));
            }
            PipeOp::SetOp { op, queries, .. } => {
                if queries.len() > 1 {
                    let op_name = match op {
                        crate::ast::SetOpKind::Union => "UNION",
                        crate::ast::SetOpKind::Intersect => "INTERSECT",
                        crate::ast::SetOpKind::Except => "EXCEPT",
                    };
                    return Err(CompileError::unsupported_in_dialect(
                        format!("multi-branch |> {op_name}"),
                        "databricks",
                        input,
                        stage.span,
                        format!("Chain separate `|> {op_name} (...)` stages in Databricks SQL, or pass `--dialect googlesql`."),
                    ));
                }
                for q in queries {
                    validate_query_databricks(q, input)?;
                }
            }
            PipeOp::Where { predicate } => validate_expr(predicate, input)?,
            PipeOp::Select { items, .. } | PipeOp::Extend { items } => {
                for item in items {
                    validate_expr(&item.expr, input)?;
                }
            }
            PipeOp::Set { assignments } => {
                for a in assignments {
                    validate_expr(&a.value, input)?;
                }
            }
            PipeOp::Aggregate { items, group_by } => {
                for item in items.iter().chain(group_by.iter()) {
                    validate_expr(&item.expr, input)?;
                }
            }
            PipeOp::OrderBy { items } => {
                for item in items {
                    validate_expr(&item.expr, input)?;
                }
            }
            PipeOp::Limit { count, offset } => {
                if let Some(c) = count {
                    validate_expr(c, input)?;
                }
                if let Some(o) = offset {
                    validate_expr(o, input)?;
                }
            }
            PipeOp::Join {
                target, condition, ..
            } => {
                validate_table_source(target, input)?;
                if let Some(crate::ast::JoinCondition::On(expr)) = condition {
                    validate_expr(expr, input)?;
                }
            }
            PipeOp::TableSample {
                amount, repeatable, ..
            } => {
                validate_expr(amount, input)?;
                if let Some(r) = repeatable {
                    validate_expr(r, input)?;
                }
            }
            PipeOp::Call { args, .. } => {
                for a in args {
                    validate_expr(a, input)?;
                }
            }
            PipeOp::Pivot {
                aggregates, values, ..
            } => {
                for a in aggregates {
                    validate_expr(&a.expr, input)?;
                }
                for v in values {
                    validate_expr(&v.expr, input)?;
                }
            }
            PipeOp::Drop { .. } | PipeOp::As { .. } | PipeOp::Unpivot { .. } => {}
        }
    }

    Ok(())
}

fn validate_table_source(source: &TableSource, input: &str) -> Result<(), CompileError> {
    match source {
        TableSource::Table { .. } => Ok(()),
        TableSource::Subquery { query, .. } => validate_query_databricks(query, input),
        TableSource::Function { args, .. } => {
            for a in args {
                validate_expr(a, input)?;
            }
            Ok(())
        }
    }
}

fn validate_expr(expr: &SqlExpr, input: &str) -> Result<(), CompileError> {
    for part in &expr.parts {
        match part {
            ExprPart::Token(_) => {}
            ExprPart::Paren(inner, _) => validate_expr(inner, input)?,
            ExprPart::Subquery(sub, _) => validate_query_databricks(sub, input)?,
        }
    }
    Ok(())
}
