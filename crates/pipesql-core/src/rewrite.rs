//! AST-level dialect rewriter (`GoogleSql` constructs -> `Databricks` equivalents).

use crate::ast::{
    Cte, ExprPart, ExprToken, ExprTokenKind, FromClause, Ident, IdentKind, InlineJoin,
    JoinCondition, PipeDialect, PipeOp, PipeStage, PivotValue, Query, QueryBase, SelectItem,
    SetAssignment, Span, SqlExpr, TableSource,
};
use crate::error::ParseError;
use crate::fmt::{format_queries, format_query};
use crate::{parse, parse_script};

/// Rewrite a parsed [`Query`] AST for compatibility with `dialect`, returning the rewritten
/// query and the number of rewrites applied.
pub fn rewrite_query(query: &Query, dialect: PipeDialect) -> (Query, usize) {
    if dialect == PipeDialect::GoogleSql {
        return (query.clone(), 0);
    }
    let mut count = 0usize;
    let rewritten = rewrite_query_databricks(query, &mut count);
    (rewritten, count)
}

/// Parse, rewrite, and format a single Pipe SQL query for `dialect`.
/// Returns `(sql, rewrite_count)`. When `rewrite_count == 0`, the original input is returned unchanged.
pub fn rewrite_sql(input: &str, dialect: PipeDialect) -> Result<(String, usize), ParseError> {
    let query = parse(input)?;
    let (rewritten, count) = rewrite_query(&query, dialect);
    if count == 0 {
        Ok((input.to_string(), 0))
    } else {
        Ok((format_query(&rewritten), count))
    }
}

/// Parse, rewrite, and format a multi-statement Pipe SQL script for `dialect`.
/// Returns `(script, rewrite_count)`. When `rewrite_count == 0`, the original input is returned unchanged.
pub fn rewrite_script(input: &str, dialect: PipeDialect) -> Result<(String, usize), ParseError> {
    let queries = parse_script(input)?;
    if dialect == PipeDialect::GoogleSql {
        return Ok((input.to_string(), 0));
    }
    let mut total_count = 0usize;
    let mut out_queries = Vec::with_capacity(queries.len());
    for q in &queries {
        let (rewritten, c) = rewrite_query(q, dialect);
        total_count += c;
        out_queries.push(rewritten);
    }
    if total_count == 0 {
        Ok((input.to_string(), 0))
    } else {
        Ok((format_queries(&out_queries), total_count))
    }
}

fn rewrite_query_databricks(query: &Query, count: &mut usize) -> Query {
    let ctes = query
        .ctes
        .iter()
        .map(|cte| Cte {
            name: cte.name.clone(),
            columns: cte.columns.clone(),
            query: Box::new(rewrite_query_databricks(&cte.query, count)),
            span: cte.span,
        })
        .collect();

    let base = rewrite_base(&query.base, count);
    let mut stages = Vec::with_capacity(query.stages.len());

    for stage in &query.stages {
        match &stage.op {
            PipeOp::Distinct => {
                *count += 1;
                let star_expr = SqlExpr {
                    parts: vec![ExprPart::Token(ExprToken {
                        kind: ExprTokenKind::Star,
                        text: "*".to_string(),
                        span: stage.span,
                    })],
                    span: stage.span,
                };
                stages.push(PipeStage {
                    comments: stage.comments.clone(),
                    op: PipeOp::Select {
                        distinct: true,
                        items: vec![SelectItem {
                            expr: star_expr,
                            alias: None,
                            span: stage.span,
                        }],
                    },
                    span: stage.span,
                });
            }
            PipeOp::Rename { renames } => {
                *count += 1;
                let mut extend_items = Vec::new();
                let mut drop_cols = Vec::new();
                for r in renames {
                    if r.old_name
                        .unquoted_name()
                        .eq_ignore_ascii_case(&r.new_name.unquoted_name())
                    {
                        continue;
                    }
                    extend_items.push(SelectItem {
                        expr: ident_to_expr(&r.old_name),
                        alias: Some(r.new_name.clone()),
                        span: r.span,
                    });
                    drop_cols.push(r.old_name.clone());
                }
                if extend_items.is_empty() {
                    if !stage.comments.is_empty() {
                        // Preserve comments even if every rename in the list was a no-op.
                    }
                } else {
                    stages.push(PipeStage {
                        comments: stage.comments.clone(),
                        op: PipeOp::Extend {
                            items: extend_items,
                        },
                        span: stage.span,
                    });
                    stages.push(PipeStage {
                        comments: Vec::new(),
                        op: PipeOp::Drop { columns: drop_cols },
                        span: stage.span,
                    });
                }
            }
            PipeOp::Window { items } => {
                *count += 1;
                stages.push(PipeStage {
                    comments: stage.comments.clone(),
                    op: PipeOp::Extend {
                        items: rewrite_select_items(items, count),
                    },
                    span: stage.span,
                });
            }
            PipeOp::SetOp {
                op,
                quantifier,
                by_name,
                queries,
            } => {
                if queries.len() > 1 {
                    *count += 1;
                    for (idx, sub_q) in queries.iter().enumerate() {
                        stages.push(PipeStage {
                            comments: if idx == 0 {
                                stage.comments.clone()
                            } else {
                                Vec::new()
                            },
                            op: PipeOp::SetOp {
                                op: *op,
                                quantifier: *quantifier,
                                by_name: *by_name,
                                queries: vec![rewrite_query_databricks(sub_q, count)],
                            },
                            span: stage.span,
                        });
                    }
                } else {
                    let rewritten_branches: Vec<Query> = queries
                        .iter()
                        .map(|q| rewrite_query_databricks(q, count))
                        .collect();
                    stages.push(PipeStage {
                        comments: stage.comments.clone(),
                        op: PipeOp::SetOp {
                            op: *op,
                            quantifier: *quantifier,
                            by_name: *by_name,
                            queries: rewritten_branches,
                        },
                        span: stage.span,
                    });
                }
            }
            other => {
                stages.push(PipeStage {
                    comments: stage.comments.clone(),
                    op: rewrite_other_op(other, count),
                    span: stage.span,
                });
            }
        }
    }

    Query {
        leading_comments: query.leading_comments.clone(),
        with_recursive: query.with_recursive,
        ctes,
        base,
        stages,
        trailing_semicolon: query.trailing_semicolon,
        trailing_comments: query.trailing_comments.clone(),
        span: query.span,
    }
}

fn rewrite_base(base: &QueryBase, count: &mut usize) -> QueryBase {
    match base {
        QueryBase::From(from) => QueryBase::From(FromClause {
            source: rewrite_table_source(&from.source, count),
            alias: from.alias.clone(),
            joins: from
                .joins
                .iter()
                .map(|j| InlineJoin {
                    kind: j.kind,
                    target: rewrite_table_source(&j.target, count),
                    alias: j.alias.clone(),
                    condition: j.condition.as_ref().map(|c| match c {
                        JoinCondition::On(e) => JoinCondition::On(rewrite_expr(e, count)),
                        JoinCondition::Using(cols) => JoinCondition::Using(cols.clone()),
                    }),
                    span: j.span,
                })
                .collect(),
            span: from.span,
        }),
        QueryBase::Select(expr) => QueryBase::Select(rewrite_expr(expr, count)),
        QueryBase::Values(expr) => QueryBase::Values(rewrite_expr(expr, count)),
        QueryBase::Subquery { query, alias, span } => QueryBase::Subquery {
            query: Box::new(rewrite_query_databricks(query, count)),
            alias: alias.clone(),
            span: *span,
        },
    }
}

fn rewrite_table_source(source: &TableSource, count: &mut usize) -> TableSource {
    match source {
        TableSource::Table { .. } => source.clone(),
        TableSource::Subquery { query, span } => TableSource::Subquery {
            query: Box::new(rewrite_query_databricks(query, count)),
            span: *span,
        },
        TableSource::Function { name, args, span } => TableSource::Function {
            name: name.clone(),
            args: args.iter().map(|a| rewrite_expr(a, count)).collect(),
            span: *span,
        },
    }
}

fn rewrite_other_op(op: &PipeOp, count: &mut usize) -> PipeOp {
    match op {
        PipeOp::Where { predicate } => PipeOp::Where {
            predicate: rewrite_expr(predicate, count),
        },
        PipeOp::Select { distinct, items } => PipeOp::Select {
            distinct: *distinct,
            items: rewrite_select_items(items, count),
        },
        PipeOp::Extend { items } => PipeOp::Extend {
            items: rewrite_select_items(items, count),
        },
        PipeOp::Set { assignments } => PipeOp::Set {
            assignments: assignments
                .iter()
                .map(|a| SetAssignment {
                    column: a.column.clone(),
                    value: rewrite_expr(&a.value, count),
                    span: a.span,
                })
                .collect(),
        },
        PipeOp::Aggregate { items, group_by } => PipeOp::Aggregate {
            items: rewrite_select_items(items, count),
            group_by: rewrite_select_items(group_by, count),
        },
        PipeOp::OrderBy { items } => PipeOp::OrderBy {
            items: items
                .iter()
                .map(|item| crate::ast::OrderByItem {
                    expr: rewrite_expr(&item.expr, count),
                    direction: item.direction,
                    nulls: item.nulls,
                    span: item.span,
                })
                .collect(),
        },
        PipeOp::Limit { count: c, offset } => PipeOp::Limit {
            count: c.as_ref().map(|e| rewrite_expr(e, count)),
            offset: offset.as_ref().map(|e| rewrite_expr(e, count)),
        },
        PipeOp::Join {
            kind,
            target,
            alias,
            condition,
        } => PipeOp::Join {
            kind: *kind,
            target: rewrite_table_source(target, count),
            alias: alias.clone(),
            condition: condition.as_ref().map(|c| match c {
                JoinCondition::On(e) => JoinCondition::On(rewrite_expr(e, count)),
                JoinCondition::Using(cols) => JoinCondition::Using(cols.clone()),
            }),
        },
        PipeOp::TableSample {
            method,
            amount,
            unit,
            repeatable,
        } => PipeOp::TableSample {
            method: method.clone(),
            amount: rewrite_expr(amount, count),
            unit: *unit,
            repeatable: repeatable.as_ref().map(|e| rewrite_expr(e, count)),
        },
        PipeOp::Call {
            function,
            args,
            alias,
        } => PipeOp::Call {
            function: function.clone(),
            args: args.iter().map(|a| rewrite_expr(a, count)).collect(),
            alias: alias.clone(),
        },
        PipeOp::Pivot {
            aggregates,
            for_column,
            values,
        } => PipeOp::Pivot {
            aggregates: rewrite_select_items(aggregates, count),
            for_column: for_column.clone(),
            values: values
                .iter()
                .map(|v| PivotValue {
                    expr: rewrite_expr(&v.expr, count),
                    alias: v.alias.clone(),
                    span: v.span,
                })
                .collect(),
        },
        PipeOp::Drop { .. }
        | PipeOp::As { .. }
        | PipeOp::Unpivot { .. }
        | PipeOp::Distinct
        | PipeOp::Rename { .. }
        | PipeOp::Window { .. }
        | PipeOp::SetOp { .. } => op.clone(),
    }
}

fn rewrite_select_items(items: &[SelectItem], count: &mut usize) -> Vec<SelectItem> {
    items
        .iter()
        .map(|item| SelectItem {
            expr: rewrite_expr(&item.expr, count),
            alias: item.alias.clone(),
            span: item.span,
        })
        .collect()
}

fn rewrite_expr(expr: &SqlExpr, count: &mut usize) -> SqlExpr {
    let parts = expr
        .parts
        .iter()
        .map(|p| match p {
            ExprPart::Token(t) => ExprPart::Token(t.clone()),
            ExprPart::Paren(inner, s) => ExprPart::Paren(Box::new(rewrite_expr(inner, count)), *s),
            ExprPart::Subquery(sub, s) => {
                ExprPart::Subquery(Box::new(rewrite_query_databricks(sub, count)), *s)
            }
        })
        .collect();
    SqlExpr {
        parts,
        span: expr.span,
    }
}

fn ident_to_expr(ident: &Ident) -> SqlExpr {
    let kind = match ident.kind {
        IdentKind::Unquoted => ExprTokenKind::Word,
        IdentKind::DoubleQuoted => ExprTokenKind::QuotedIdent,
        IdentKind::BacktickQuoted => ExprTokenKind::BacktickIdent,
    };
    SqlExpr {
        parts: vec![ExprPart::Token(ExprToken {
            kind,
            text: ident.raw.clone(),
            span: ident.span,
        })],
        span: Span::new(
            ident.span.start,
            ident.span.end,
            ident.span.start_pos,
            ident.span.end_pos,
        ),
    }
}
