//! Multi-dialect SQL lowering (`ansi`, `datafusion`, `duckdb`).

use crate::ast::{
    Dialect, ExprPart, ExprToken, ExprTokenKind, FromClause, Ident, IdentKind, InlineJoin,
    JoinCondition, JoinKind, NullsOrder, OrderByItem, PipeOp, PivotValue, Query, QueryBase,
    SampleUnit, SelectItem, SetOpKind, SetQuantifier, SortDirection, Span, SqlExpr, TableSource,
};
use crate::error::CompileError;
use crate::fmt::needs_space;
use crate::CompileOptions;
use std::collections::BTreeMap;

/// Lower a parsed [`Query`] AST into standard SQL for the requested dialect.
pub fn lower_query(query: &Query, opts: &CompileOptions) -> Result<String, CompileError> {
    let schemas = BTreeMap::new();
    lower_query_with_schemas(query, opts, &schemas)
}

/// Lower a parsed [`Query`] AST into standard SQL using known table column schemas.
pub fn lower_query_with_schemas(
    query: &Query,
    opts: &CompileOptions,
    schemas: &BTreeMap<String, Vec<String>>,
) -> Result<String, CompileError> {
    let mut counter = 0usize;
    let mut sql = lower_query_with_counter(query, opts, &mut counter, schemas)?;
    if query.trailing_semicolon {
        sql.push(';');
    }
    Ok(sql)
}

fn lower_query_with_counter(
    query: &Query,
    opts: &CompileOptions,
    counter: &mut usize,
    schemas: &BTreeMap<String, Vec<String>>,
) -> Result<String, CompileError> {
    let dialect = opts.dialect;
    let mut ctes: Vec<(String, String)> = Vec::new();
    let mut local_schemas = schemas.clone();

    for user_cte in &query.ctes {
        let mut cte_name = user_cte.name.render(dialect);
        if !user_cte.columns.is_empty() {
            let cols: Vec<String> = user_cte.columns.iter().map(|c| c.render(dialect)).collect();
            cte_name.push('(');
            cte_name.push_str(&cols.join(", "));
            cte_name.push(')');
            local_schemas.insert(
                user_cte.name.unquoted_name().to_ascii_lowercase(),
                user_cte.columns.iter().map(|c| c.unquoted_name()).collect(),
            );
        }
        let body = lower_query_with_counter(&user_cte.query, opts, counter, &local_schemas)?;
        ctes.push((cte_name, body));
    }

    // Fast path: standard SELECT/VALUES with no pipe stages.
    if query.stages.is_empty() {
        let select_sql = match &query.base {
            QueryBase::From(from) => {
                format!(
                    "SELECT * FROM {}",
                    lower_from_clause(from, opts, counter, &local_schemas)?
                )
            }
            QueryBase::Select(expr) | QueryBase::Values(expr) => {
                lower_expr(expr, opts, counter, &local_schemas)?
            }
            QueryBase::Subquery {
                query: sub, alias, ..
            } => {
                let inner = lower_query_with_counter(sub, opts, counter, &local_schemas)?;
                if let Some(a) = alias {
                    format!("SELECT * FROM ({inner}) AS {}", a.render(dialect))
                } else {
                    inner
                }
            }
        };
        return Ok(render_with_ctes(
            query.with_recursive,
            &ctes,
            &select_sql,
            opts.pretty,
        ));
    }

    let (base_sql, mut current_alias, mut current_columns) = match &query.base {
        QueryBase::From(from) => {
            let alias = if let Some(a) = &from.alias {
                Some(a.render(dialect))
            } else if from.joins.is_empty() {
                match &from.source {
                    TableSource::Table { parts, .. } => parts.last().map(|p| p.render(dialect)),
                    _ => None,
                }
            } else {
                None
            };
            let cols = if from.joins.is_empty() {
                match &from.source {
                    TableSource::Table { parts, .. } => lookup_table_schema(parts, &local_schemas),
                    _ => None,
                }
            } else {
                None
            };
            let sql = format!(
                "SELECT * FROM {}",
                lower_from_clause(from, opts, counter, &local_schemas)?
            );
            (sql, alias, cols)
        }
        QueryBase::Select(expr) | QueryBase::Values(expr) => {
            (lower_expr(expr, opts, counter, &local_schemas)?, None, None)
        }
        QueryBase::Subquery {
            query: sub, alias, ..
        } => {
            let inner = lower_query_with_counter(sub, opts, counter, &local_schemas)?;
            let a = alias.as_ref().map(|id| id.render(dialect));
            (inner, a, None)
        }
    };

    let mut current_cte = next_cte_name(counter);
    ctes.push((current_cte.clone(), base_sql));

    let stages = &query.stages;
    let mut i = 0usize;
    let mut final_select: Option<String> = None;

    while i < stages.len() {
        let stage = &stages[i];
        match &stage.op {
            PipeOp::As { alias } => {
                current_alias = Some(alias.render(dialect));
                i += 1;
            }
            PipeOp::Join { .. } => {
                // Fuse consecutive JOINs + immediately following WHERE(s) + optional SELECT
                // so both LHS and RHS aliases remain visible without column collisions.
                let mut from_part = from_ref(&current_cte, current_alias.as_deref());
                while i < stages.len() {
                    if let PipeOp::Join {
                        kind,
                        target,
                        alias,
                        condition,
                    } = &stages[i].op
                    {
                        from_part.push(' ');
                        from_part.push_str(&lower_join_clause(
                            *kind,
                            target,
                            alias.as_ref(),
                            condition.as_ref(),
                            opts,
                            counter,
                            &local_schemas,
                        )?);
                        i += 1;
                    } else {
                        break;
                    }
                }

                let mut where_preds = Vec::new();
                while i < stages.len() {
                    if let PipeOp::Where { predicate } = &stages[i].op {
                        where_preds.push(format!(
                            "({})",
                            lower_expr(predicate, opts, counter, &local_schemas)?
                        ));
                        i += 1;
                    } else {
                        break;
                    }
                }

                let where_clause = if where_preds.is_empty() {
                    None
                } else {
                    Some(where_preds.join(" AND "))
                };

                let mut fused_cols = None;
                let sql = if i < stages.len() {
                    match &stages[i].op {
                        // Preserve `SELECT` as its own stage when followed by `PIVOT` in DataFusion
                        // so the `(SELECT, PIVOT)` fusion can rewrite it to conditional aggregation.
                        PipeOp::Select { distinct, items }
                            if !(dialect == Dialect::DataFusion
                                && !*distinct
                                && matches!(
                                    stages.get(i + 1).map(|s| &s.op),
                                    Some(PipeOp::Pivot { .. })
                                )) =>
                        {
                            i += 1;
                            fused_cols = items
                                .iter()
                                .map(select_item_output_ident)
                                .collect::<Option<Vec<_>>>();
                            let proj_sql =
                                lower_select_items(items, opts, counter, &local_schemas)?;
                            let kw = if *distinct {
                                "SELECT DISTINCT"
                            } else {
                                "SELECT"
                            };
                            if let Some(pred) = &where_clause {
                                format!("{kw} {proj_sql} FROM {from_part} WHERE {pred}")
                            } else {
                                format!("{kw} {proj_sql} FROM {from_part}")
                            }
                        }
                        PipeOp::Aggregate { items, group_by } => {
                            i += 1;
                            fused_cols = group_by
                                .iter()
                                .chain(items.iter())
                                .map(select_item_output_ident)
                                .collect::<Option<Vec<_>>>();
                            lower_aggregate_sql(
                                items,
                                group_by,
                                &from_part,
                                where_clause.as_deref(),
                                opts,
                                counter,
                                &local_schemas,
                            )?
                        }
                        _ => {
                            if let Some(pred) = &where_clause {
                                format!("SELECT * FROM {from_part} WHERE {pred}")
                            } else {
                                format!("SELECT * FROM {from_part}")
                            }
                        }
                    }
                } else if let Some(pred) = &where_clause {
                    format!("SELECT * FROM {from_part} WHERE {pred}")
                } else {
                    format!("SELECT * FROM {from_part}")
                };

                current_alias = None;
                current_columns = fused_cols;
                if i == stages.len() {
                    final_select = Some(sql);
                } else {
                    let next_cte = next_cte_name(counter);
                    ctes.push((next_cte.clone(), sql));
                    current_cte = next_cte;
                }
            }
            PipeOp::OrderBy { items } => {
                let order_sql = lower_order_by_items(items, opts, counter, &local_schemas)?;
                let mut sql = format!(
                    "SELECT * FROM {} ORDER BY {order_sql}",
                    from_ref(&current_cte, current_alias.as_deref())
                );
                if i + 1 < stages.len() {
                    if let PipeOp::Limit { count, offset } = &stages[i + 1].op {
                        if let Some(c) = count {
                            sql.push_str(" LIMIT ");
                            sql.push_str(&lower_expr(c, opts, counter, &local_schemas)?);
                        }
                        if let Some(off) = offset {
                            sql.push_str(" OFFSET ");
                            sql.push_str(&lower_expr(off, opts, counter, &local_schemas)?);
                        }
                        i += 1;
                    }
                }
                i += 1;
                if i == stages.len() {
                    final_select = Some(sql);
                } else {
                    let next_cte = next_cte_name(counter);
                    ctes.push((next_cte.clone(), sql));
                    current_cte = next_cte;
                }
            }
            PipeOp::Select { distinct, items } if !*distinct => {
                if let Some(PipeOp::Pivot {
                    aggregates,
                    for_column,
                    values,
                }) = stages.get(i + 1).map(|s| &s.op)
                {
                    if dialect == Dialect::DataFusion {
                        let sql = lower_select_pivot_datafusion(
                            items,
                            aggregates,
                            for_column,
                            values,
                            &from_ref(&current_cte, current_alias.as_deref()),
                            opts,
                            counter,
                            &local_schemas,
                        )?;
                        current_alias = None;
                        current_columns = None;
                        i += 2;
                        if i == stages.len() {
                            final_select = Some(sql);
                        } else {
                            let next_cte = next_cte_name(counter);
                            ctes.push((next_cte.clone(), sql));
                            current_cte = next_cte;
                        }
                        continue;
                    }
                }
                let (sql, next_alias) = lower_single_stage(
                    &stage.op,
                    &current_cte,
                    current_alias.as_deref(),
                    opts,
                    counter,
                    &local_schemas,
                )?;
                current_alias = next_alias;
                current_columns = update_columns_after_stage(current_columns, &stage.op);
                i += 1;
                if i == stages.len() {
                    final_select = Some(sql);
                } else {
                    let next_cte = next_cte_name(counter);
                    ctes.push((next_cte.clone(), sql));
                    current_cte = next_cte;
                }
            }
            PipeOp::Pivot {
                aggregates,
                for_column,
                values,
            } if dialect == Dialect::DataFusion => {
                if let Some(cols) = current_columns.take() {
                    let synth_items = select_items_from_cols(&cols);
                    let sql = lower_select_pivot_datafusion(
                        &synth_items,
                        aggregates,
                        for_column,
                        values,
                        &from_ref(&current_cte, current_alias.as_deref()),
                        opts,
                        counter,
                        &local_schemas,
                    )?;
                    current_alias = None;
                    i += 1;
                    if i == stages.len() {
                        final_select = Some(sql);
                    } else {
                        let next_cte = next_cte_name(counter);
                        ctes.push((next_cte.clone(), sql));
                        current_cte = next_cte;
                    }
                } else {
                    return Err(CompileError::lowering(
                        "PIVOT lowering in DataFusion requires a known input schema (register tables or add a preceding `|> SELECT <group_cols>, <pivot_col>, <val_col>` stage)",
                    ));
                }
            }
            _ => {
                let (sql, next_alias) = lower_single_stage(
                    &stage.op,
                    &current_cte,
                    current_alias.as_deref(),
                    opts,
                    counter,
                    &local_schemas,
                )?;
                current_alias = next_alias;
                current_columns = update_columns_after_stage(current_columns, &stage.op);
                i += 1;
                if i == stages.len() {
                    final_select = Some(sql);
                } else {
                    let next_cte = next_cte_name(counter);
                    ctes.push((next_cte.clone(), sql));
                    current_cte = next_cte;
                }
            }
        }
    }

    let outer = final_select.unwrap_or_else(|| {
        format!(
            "SELECT * FROM {}",
            from_ref(&current_cte, current_alias.as_deref())
        )
    });

    Ok(render_with_ctes(
        query.with_recursive,
        &ctes,
        &outer,
        opts.pretty,
    ))
}

fn lower_single_stage(
    op: &PipeOp,
    prev_cte: &str,
    prev_alias: Option<&str>,
    opts: &CompileOptions,
    counter: &mut usize,
    schemas: &BTreeMap<String, Vec<String>>,
) -> Result<(String, Option<String>), CompileError> {
    let dialect = opts.dialect;
    let from = from_ref(prev_cte, prev_alias);
    let keep_alias = prev_alias.map(str::to_string);

    match op {
        PipeOp::Where { predicate } => {
            let pred = lower_expr(predicate, opts, counter, schemas)?;
            Ok((format!("SELECT * FROM {from} WHERE {pred}"), keep_alias))
        }
        PipeOp::Select { distinct, items } => {
            let proj = lower_select_items(items, opts, counter, schemas)?;
            let kw = if *distinct {
                "SELECT DISTINCT"
            } else {
                "SELECT"
            };
            Ok((format!("{kw} {proj} FROM {from}"), None))
        }
        PipeOp::Extend { items } => {
            let proj = lower_select_items(items, opts, counter, schemas)?;
            Ok((format!("SELECT *, {proj} FROM {from}"), keep_alias))
        }
        PipeOp::Set { assignments } => {
            let sql = match dialect {
                Dialect::DataFusion | Dialect::DuckDb => {
                    let mut parts = Vec::with_capacity(assignments.len());
                    for a in assignments {
                        let val = lower_expr(&a.value, opts, counter, schemas)?;
                        let col = a.column.render(dialect);
                        parts.push(format!("{val} AS {col}"));
                    }
                    format!("SELECT * REPLACE ({}) FROM {from}", parts.join(", "))
                }
                Dialect::Ansi => {
                    let cols: Vec<String> = assignments
                        .iter()
                        .map(|a| a.column.render(dialect))
                        .collect();
                    let mut exprs = Vec::with_capacity(assignments.len());
                    for a in assignments {
                        let val = lower_expr(&a.value, opts, counter, schemas)?;
                        let col = a.column.render(dialect);
                        exprs.push(format!("{val} AS {col}"));
                    }
                    format!(
                        "SELECT * EXCEPT ({}), {} FROM {from}",
                        cols.join(", "),
                        exprs.join(", ")
                    )
                }
            };
            Ok((sql, keep_alias))
        }
        PipeOp::Drop { columns } => {
            let cols: Vec<String> = columns.iter().map(|c| c.render(dialect)).collect();
            let sql = match dialect {
                Dialect::DataFusion | Dialect::DuckDb => {
                    format!("SELECT * EXCLUDE ({}) FROM {from}", cols.join(", "))
                }
                Dialect::Ansi => {
                    format!("SELECT * EXCEPT ({}) FROM {from}", cols.join(", "))
                }
            };
            Ok((sql, None))
        }
        PipeOp::Rename { renames } => {
            let sql = match dialect {
                Dialect::DuckDb => {
                    let pairs: Vec<String> = renames
                        .iter()
                        .map(|r| {
                            format!(
                                "{} AS {}",
                                r.old_name.render(dialect),
                                r.new_name.render(dialect)
                            )
                        })
                        .collect();
                    format!("SELECT * RENAME ({}) FROM {from}", pairs.join(", "))
                }
                Dialect::DataFusion => {
                    let excludes: Vec<String> =
                        renames.iter().map(|r| r.old_name.render(dialect)).collect();
                    let aliases: Vec<String> = renames
                        .iter()
                        .map(|r| {
                            format!(
                                "{} AS {}",
                                r.old_name.render(dialect),
                                r.new_name.render(dialect)
                            )
                        })
                        .collect();
                    format!(
                        "SELECT * EXCLUDE ({}), {} FROM {from}",
                        excludes.join(", "),
                        aliases.join(", ")
                    )
                }
                Dialect::Ansi => {
                    let excepts: Vec<String> =
                        renames.iter().map(|r| r.old_name.render(dialect)).collect();
                    let aliases: Vec<String> = renames
                        .iter()
                        .map(|r| {
                            format!(
                                "{} AS {}",
                                r.old_name.render(dialect),
                                r.new_name.render(dialect)
                            )
                        })
                        .collect();
                    format!(
                        "SELECT * EXCEPT ({}), {} FROM {from}",
                        excepts.join(", "),
                        aliases.join(", ")
                    )
                }
            };
            Ok((sql, None))
        }
        PipeOp::Aggregate { items, group_by } => {
            let sql = lower_aggregate_sql(items, group_by, &from, None, opts, counter, schemas)?;
            Ok((sql, None))
        }
        PipeOp::Limit { count, offset } => {
            let mut sql = format!("SELECT * FROM {from}");
            if let Some(c) = count {
                sql.push_str(" LIMIT ");
                sql.push_str(&lower_expr(c, opts, counter, schemas)?);
            }
            if let Some(off) = offset {
                sql.push_str(" OFFSET ");
                sql.push_str(&lower_expr(off, opts, counter, schemas)?);
            }
            Ok((sql, keep_alias))
        }
        PipeOp::Distinct => Ok((format!("SELECT DISTINCT * FROM {from}"), keep_alias)),
        PipeOp::Window { items } => {
            let proj = lower_select_items(items, opts, counter, schemas)?;
            Ok((format!("SELECT *, {proj} FROM {from}"), keep_alias))
        }
        PipeOp::SetOp {
            op: set_op,
            quantifier,
            by_name,
            queries,
        } => {
            let op_kw = match set_op {
                SetOpKind::Union => "UNION",
                SetOpKind::Intersect => "INTERSECT",
                SetOpKind::Except => "EXCEPT",
            };
            let quant_kw = match quantifier {
                SetQuantifier::Default => "",
                SetQuantifier::Distinct => " DISTINCT",
                SetQuantifier::All => " ALL",
            };
            let by_name_kw = if *by_name { " BY NAME" } else { "" };

            let mut sql = format!("SELECT * FROM {prev_cte}");
            for rhs in queries {
                let rhs_lowered = lower_query_with_counter(rhs, opts, counter, schemas)?;
                let rhs_branch = wrap_setop_branch(rhs, &rhs_lowered);
                sql.push_str(&format!(" {op_kw}{quant_kw}{by_name_kw} {rhs_branch}"));
            }
            Ok((sql, None))
        }
        PipeOp::TableSample {
            method,
            amount,
            unit,
            repeatable,
        } => {
            let amt = lower_expr(amount, opts, counter, schemas)?;
            let sql = match dialect {
                Dialect::DataFusion => match unit {
                    SampleUnit::Percent => {
                        format!("SELECT * FROM {from} WHERE random() < ({amt} / 100.0)")
                    }
                    SampleUnit::Rows => {
                        format!("SELECT * FROM {from} ORDER BY random() LIMIT {amt}")
                    }
                },
                Dialect::DuckDb | Dialect::Ansi => {
                    let m = method
                        .as_ref()
                        .map(|id| format!("{} ", id.render(dialect)))
                        .unwrap_or_default();
                    let u = match unit {
                        SampleUnit::Percent => "PERCENT",
                        SampleUnit::Rows => "ROWS",
                    };
                    let rep = if let Some(seed) = repeatable {
                        format!(" REPEATABLE ({})", lower_expr(seed, opts, counter, schemas)?)
                    } else {
                        String::new()
                    };
                    format!("SELECT * FROM {from} TABLESAMPLE {m}({amt} {u}){rep}")
                }
            };
            Ok((sql, keep_alias))
        }
        PipeOp::Call {
            function,
            args,
            alias,
        } => {
            let fn_name = render_qualified_ident(function, dialect);
            let mut rendered_args = Vec::with_capacity(args.len() + 1);
            rendered_args.push(match dialect {
                Dialect::DataFusion => prev_cte.to_string(),
                Dialect::DuckDb => format!("(SELECT * FROM {prev_cte})"),
                Dialect::Ansi => format!("TABLE {prev_cte}"),
            });
            for arg in args {
                rendered_args.push(lower_expr(arg, opts, counter, schemas)?);
            }
            let out_alias = alias.as_ref().map(|a| a.render(dialect));
            let sql = if let Some(a) = &out_alias {
                format!(
                    "SELECT * FROM {fn_name}({}) AS {a}",
                    rendered_args.join(", ")
                )
            } else {
                format!("SELECT * FROM {fn_name}({})", rendered_args.join(", "))
            };
            Ok((sql, out_alias))
        }
        PipeOp::Pivot {
            aggregates,
            for_column,
            values,
        } => match dialect {
            Dialect::DataFusion => Err(CompileError::lowering(
                "PIVOT lowering in DataFusion requires a known input schema (register tables or add a preceding `|> SELECT <group_cols>, <pivot_col>, <val_col>` stage)",
            )),
            Dialect::DuckDb | Dialect::Ansi => {
                let agg_sql = lower_select_items(aggregates, opts, counter, schemas)?;
                let mut val_sqls = Vec::with_capacity(values.len());
                for v in values {
                    let expr_sql = lower_expr(&v.expr, opts, counter, schemas)?;
                    if let Some(a) = &v.alias {
                        val_sqls.push(format!("{expr_sql} AS {}", a.render(dialect)));
                    } else {
                        val_sqls.push(expr_sql);
                    }
                }
                Ok((
                    format!(
                        "SELECT * FROM {from} PIVOT ({agg_sql} FOR {} IN ({}))",
                        for_column.render(dialect),
                        val_sqls.join(", ")
                    ),
                    None,
                ))
            }
        },
        PipeOp::Unpivot {
            include_nulls,
            value_column,
            name_column,
            columns,
        } => match dialect {
            Dialect::DataFusion => {
                let all_cols: Vec<String> =
                    columns.iter().map(|c| c.column.render(dialect)).collect();
                let exclude_list = all_cols.join(", ");
                let val_col = value_column.render(dialect);
                let name_col = name_column.render(dialect);
                let mut branches = Vec::with_capacity(columns.len());
                for c in columns {
                    let col_sql = c.column.render(dialect);
                    let label = c
                        .alias
                        .as_ref()
                        .map(|a| a.unquoted_name())
                        .unwrap_or_else(|| c.column.unquoted_name())
                        .replace('\'', "''");
                    let filter = if *include_nulls {
                        String::new()
                    } else {
                        format!(" WHERE {col_sql} IS NOT NULL")
                    };
                    branches.push(format!(
                        "SELECT * EXCLUDE ({exclude_list}), '{label}' AS {name_col}, {col_sql} AS {val_col} FROM {from}{filter}"
                    ));
                }
                Ok((branches.join(" UNION ALL "), None))
            }
            Dialect::DuckDb | Dialect::Ansi => {
                let null_kw = if *include_nulls { "INCLUDE NULLS " } else { "" };
                let mut col_sqls = Vec::with_capacity(columns.len());
                for c in columns {
                    if let Some(a) = &c.alias {
                        col_sqls.push(format!(
                            "{} AS {}",
                            c.column.render(dialect),
                            a.render(dialect)
                        ));
                    } else {
                        col_sqls.push(c.column.render(dialect));
                    }
                }
                Ok((
                    format!(
                        "SELECT * FROM {from} UNPIVOT {null_kw}({} FOR {} IN ({}))",
                        value_column.render(dialect),
                        name_column.render(dialect),
                        col_sqls.join(", ")
                    ),
                    None,
                ))
            }
        },
        PipeOp::As { .. } | PipeOp::Join { .. } | PipeOp::OrderBy { .. } => {
            Err(CompileError::lowering(
                "internal lowering error: unexpected stage in single-stage lowering",
            ))
        }
    }
}

fn lower_from_clause(
    from: &FromClause,
    opts: &CompileOptions,
    counter: &mut usize,
    schemas: &BTreeMap<String, Vec<String>>,
) -> Result<String, CompileError> {
    let mut out = lower_table_source(&from.source, opts, counter, schemas)?;
    if let Some(alias) = &from.alias {
        out.push_str(" AS ");
        out.push_str(&alias.render(opts.dialect));
    }
    for join in &from.joins {
        out.push(' ');
        out.push_str(&lower_inline_join(join, opts, counter, schemas)?);
    }
    Ok(out)
}

fn lower_table_source(
    source: &TableSource,
    opts: &CompileOptions,
    counter: &mut usize,
    schemas: &BTreeMap<String, Vec<String>>,
) -> Result<String, CompileError> {
    match source {
        TableSource::Table { parts, .. } => Ok(render_qualified_ident(parts, opts.dialect)),
        TableSource::Subquery { query, .. } => {
            let inner = lower_query_with_counter(query, opts, counter, schemas)?;
            Ok(format!("({inner})"))
        }
        TableSource::Function { name, args, .. } => {
            let fn_name = render_qualified_ident(name, opts.dialect);
            let mut rendered = Vec::with_capacity(args.len());
            for a in args {
                rendered.push(lower_expr(a, opts, counter, schemas)?);
            }
            Ok(format!("{fn_name}({})", rendered.join(", ")))
        }
    }
}

fn lower_inline_join(
    join: &InlineJoin,
    opts: &CompileOptions,
    counter: &mut usize,
    schemas: &BTreeMap<String, Vec<String>>,
) -> Result<String, CompileError> {
    lower_join_clause(
        join.kind,
        &join.target,
        join.alias.as_ref(),
        join.condition.as_ref(),
        opts,
        counter,
        schemas,
    )
}

fn lower_join_clause(
    kind: JoinKind,
    target: &TableSource,
    alias: Option<&Ident>,
    condition: Option<&JoinCondition>,
    opts: &CompileOptions,
    counter: &mut usize,
    schemas: &BTreeMap<String, Vec<String>>,
) -> Result<String, CompileError> {
    let mut out = String::from(join_kind_sql(kind));
    out.push(' ');
    out.push_str(&lower_table_source(target, opts, counter, schemas)?);
    if let Some(a) = alias {
        out.push_str(" AS ");
        out.push_str(&a.render(opts.dialect));
    }
    if let Some(cond) = condition {
        match cond {
            JoinCondition::On(expr) => {
                out.push_str(" ON ");
                out.push_str(&lower_expr(expr, opts, counter, schemas)?);
            }
            JoinCondition::Using(cols) => {
                let rendered: Vec<String> = cols.iter().map(|c| c.render(opts.dialect)).collect();
                out.push_str(&format!(" USING ({})", rendered.join(", ")));
            }
        }
    }
    Ok(out)
}

fn join_kind_sql(kind: JoinKind) -> &'static str {
    match kind {
        JoinKind::Inner => "INNER JOIN",
        JoinKind::Left => "LEFT JOIN",
        JoinKind::Right => "RIGHT JOIN",
        JoinKind::Full => "FULL JOIN",
        JoinKind::Cross => "CROSS JOIN",
        JoinKind::LeftSemi => "LEFT SEMI JOIN",
        JoinKind::LeftAnti => "LEFT ANTI JOIN",
        JoinKind::Natural => "NATURAL JOIN",
        JoinKind::NaturalLeft => "NATURAL LEFT JOIN",
        JoinKind::NaturalRight => "NATURAL RIGHT JOIN",
        JoinKind::NaturalFull => "NATURAL FULL JOIN",
    }
}

fn lower_aggregate_sql(
    items: &[SelectItem],
    group_by: &[SelectItem],
    from: &str,
    where_clause: Option<&str>,
    opts: &CompileOptions,
    counter: &mut usize,
    schemas: &BTreeMap<String, Vec<String>>,
) -> Result<String, CompileError> {
    let dialect = opts.dialect;
    let mut select_list = Vec::new();
    let mut group_exprs = Vec::new();
    for g in group_by {
        let expr_sql = lower_expr(&g.expr, opts, counter, schemas)?;
        group_exprs.push(expr_sql.clone());
        if let Some(a) = &g.alias {
            select_list.push(format!("{expr_sql} AS {}", a.render(dialect)));
        } else {
            select_list.push(expr_sql);
        }
    }
    for item in items {
        select_list.push(lower_select_item(item, opts, counter, schemas)?);
    }
    let mut sql = format!("SELECT {} FROM {from}", select_list.join(", "));
    if let Some(pred) = where_clause {
        sql.push_str(" WHERE ");
        sql.push_str(pred);
    }
    if !group_exprs.is_empty() {
        sql.push_str(" GROUP BY ");
        sql.push_str(&group_exprs.join(", "));
    }
    Ok(sql)
}

#[allow(clippy::too_many_arguments)]
fn lower_select_pivot_datafusion(
    select_items: &[SelectItem],
    aggregates: &[SelectItem],
    for_column: &Ident,
    values: &[PivotValue],
    from: &str,
    opts: &CompileOptions,
    counter: &mut usize,
    schemas: &BTreeMap<String, Vec<String>>,
) -> Result<String, CompileError> {
    let dialect = opts.dialect;
    let for_name = for_column.unquoted_name().to_ascii_lowercase();
    let mut agg_words = std::collections::HashSet::new();
    let mut uses_star_agg = false;
    for agg in aggregates {
        collect_expr_words(&agg.expr, &mut agg_words);
        if expr_has_star(&agg.expr) {
            uses_star_agg = true;
        }
    }

    let mut group_selects = Vec::new();
    let mut group_by_exprs = Vec::new();
    for item in select_items {
        let out_name = item
            .alias
            .as_ref()
            .map(|a| a.unquoted_name())
            .or_else(|| expr_trailing_ident(&item.expr))
            .unwrap_or_default()
            .to_ascii_lowercase();
        if out_name == for_name || (!uses_star_agg && agg_words.contains(&out_name)) {
            continue;
        }
        let expr_sql = lower_expr(&item.expr, opts, counter, schemas)?;
        group_by_exprs.push(expr_sql.clone());
        if let Some(a) = &item.alias {
            group_selects.push(format!("{expr_sql} AS {}", a.render(dialect)));
        } else {
            group_selects.push(expr_sql);
        }
    }

    let for_sql = for_column.render(dialect);
    let mut pivot_exprs = Vec::new();
    let multi_agg = aggregates.len() > 1;

    for val in values {
        let val_sql = lower_expr(&val.expr, opts, counter, schemas)?;
        let val_label = pivot_value_label(val, &val_sql);
        for agg in aggregates {
            let cond_agg = rewrite_agg_with_pivot_filter(
                &agg.expr, &for_sql, &val_sql, opts, counter, schemas,
            )?;
            let col_alias = if let Some(agg_alias) = &agg.alias {
                if multi_agg {
                    format!("{val_label}_{}", agg_alias.unquoted_name())
                } else {
                    val_label.clone()
                }
            } else {
                val_label.clone()
            };
            let quoted_alias = format!("\"{}\"", col_alias.replace('"', "\"\""));
            pivot_exprs.push(format!("{cond_agg} AS {quoted_alias}"));
        }
    }

    let mut all_selects = group_selects;
    all_selects.extend(pivot_exprs);
    let mut sql = format!("SELECT {} FROM {from}", all_selects.join(", "));
    if !group_by_exprs.is_empty() {
        sql.push_str(" GROUP BY ");
        sql.push_str(&group_by_exprs.join(", "));
    }
    Ok(sql)
}

fn collect_expr_words(expr: &SqlExpr, out: &mut std::collections::HashSet<String>) {
    for part in &expr.parts {
        match part {
            ExprPart::Token(t)
                if matches!(
                    t.kind,
                    ExprTokenKind::Word | ExprTokenKind::QuotedIdent | ExprTokenKind::BacktickIdent
                ) =>
            {
                let id = Ident {
                    raw: t.text.clone(),
                    kind: match t.kind {
                        ExprTokenKind::QuotedIdent => crate::ast::IdentKind::DoubleQuoted,
                        ExprTokenKind::BacktickIdent => crate::ast::IdentKind::BacktickQuoted,
                        _ => crate::ast::IdentKind::Unquoted,
                    },
                    span: t.span,
                };
                out.insert(id.unquoted_name().to_ascii_lowercase());
            }
            ExprPart::Paren(inner, _) => collect_expr_words(inner, out),
            _ => {}
        }
    }
}

fn expr_trailing_ident(expr: &SqlExpr) -> Option<String> {
    let last = expr.parts.last()?;
    let ExprPart::Token(t) = last else {
        return None;
    };
    let kind = match t.kind {
        ExprTokenKind::Word => crate::ast::IdentKind::Unquoted,
        ExprTokenKind::QuotedIdent => crate::ast::IdentKind::DoubleQuoted,
        ExprTokenKind::BacktickIdent => crate::ast::IdentKind::BacktickQuoted,
        _ => return None,
    };
    Some(
        Ident {
            raw: t.text.clone(),
            kind,
            span: t.span,
        }
        .unquoted_name(),
    )
}

fn pivot_value_label(val: &PivotValue, rendered: &str) -> String {
    if let Some(a) = &val.alias {
        return a.unquoted_name();
    }
    let trimmed = rendered.trim();
    if let Some(inner) = trimmed
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
    {
        inner.replace("''", "'")
    } else {
        trimmed.to_string()
    }
}

fn rewrite_agg_with_pivot_filter(
    expr: &SqlExpr,
    for_sql: &str,
    val_sql: &str,
    opts: &CompileOptions,
    counter: &mut usize,
    schemas: &BTreeMap<String, Vec<String>>,
) -> Result<String, CompileError> {
    if expr.parts.len() == 2 {
        if let (ExprPart::Token(fn_tok), ExprPart::Paren(arg_expr, _)) =
            (&expr.parts[0], &expr.parts[1])
        {
            if fn_tok.kind == ExprTokenKind::Word {
                let fn_name = &fn_tok.text;
                let arg_sql = lower_expr(arg_expr, opts, counter, schemas)?;
                if arg_sql.trim() == "*" {
                    return Ok(format!(
                        "NULLIF({fn_name}(CASE WHEN {for_sql} = {val_sql} THEN 1 END), 0)"
                    ));
                }
                return Ok(format!(
                    "{fn_name}(CASE WHEN {for_sql} = {val_sql} THEN {arg_sql} END)"
                ));
            }
        }
    }
    Err(CompileError::lowering(
        "PIVOT aggregate must be a standard aggregate call such as SUM(col) or COUNT(*)",
    ))
}

fn expr_has_star(expr: &SqlExpr) -> bool {
    expr.parts.iter().any(|part| match part {
        ExprPart::Token(t) => t.kind == ExprTokenKind::Star,
        ExprPart::Paren(inner, _) => expr_has_star(inner),
        ExprPart::Subquery(_, _) => false,
    })
}

fn lower_select_items(
    items: &[SelectItem],
    opts: &CompileOptions,
    counter: &mut usize,
    schemas: &BTreeMap<String, Vec<String>>,
) -> Result<String, CompileError> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        out.push(lower_select_item(item, opts, counter, schemas)?);
    }
    Ok(out.join(", "))
}

fn lower_select_item(
    item: &SelectItem,
    opts: &CompileOptions,
    counter: &mut usize,
    schemas: &BTreeMap<String, Vec<String>>,
) -> Result<String, CompileError> {
    let expr_sql = lower_expr(&item.expr, opts, counter, schemas)?;
    if let Some(alias) = &item.alias {
        Ok(format!("{expr_sql} AS {}", alias.render(opts.dialect)))
    } else {
        Ok(expr_sql)
    }
}

fn lower_order_by_items(
    items: &[OrderByItem],
    opts: &CompileOptions,
    counter: &mut usize,
    schemas: &BTreeMap<String, Vec<String>>,
) -> Result<String, CompileError> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let mut s = lower_expr(&item.expr, opts, counter, schemas)?;
        if let Some(dir) = item.direction {
            s.push_str(match dir {
                SortDirection::Asc => " ASC",
                SortDirection::Desc => " DESC",
            });
        }
        if let Some(nulls) = item.nulls {
            s.push_str(match nulls {
                NullsOrder::First => " NULLS FIRST",
                NullsOrder::Last => " NULLS LAST",
            });
        }
        out.push(s);
    }
    Ok(out.join(", "))
}

fn lower_expr(
    expr: &SqlExpr,
    opts: &CompileOptions,
    counter: &mut usize,
    schemas: &BTreeMap<String, Vec<String>>,
) -> Result<String, CompileError> {
    let mut out = String::new();
    let mut prev: Option<&ExprPart> = None;
    for part in &expr.parts {
        if let Some(p) = prev {
            if needs_space(p, part) {
                out.push(' ');
            }
        }
        match part {
            ExprPart::Token(tok) => {
                if tok.kind == ExprTokenKind::BacktickIdent {
                    let id = Ident {
                        raw: tok.text.clone(),
                        kind: crate::ast::IdentKind::BacktickQuoted,
                        span: tok.span,
                    };
                    out.push_str(&id.render(opts.dialect));
                } else {
                    out.push_str(&tok.text);
                }
            }
            ExprPart::Paren(inner, _) => {
                out.push('(');
                out.push_str(&lower_expr(inner, opts, counter, schemas)?);
                out.push(')');
            }
            ExprPart::Subquery(sub, _) => {
                let lowered = lower_query_with_counter(sub, opts, counter, schemas)?;
                out.push('(');
                out.push_str(&lowered);
                out.push(')');
            }
        }
        prev = Some(part);
    }
    Ok(out)
}

fn render_qualified_ident(parts: &[Ident], dialect: Dialect) -> String {
    parts
        .iter()
        .map(|p| p.render(dialect))
        .collect::<Vec<_>>()
        .join(".")
}

fn next_cte_name(counter: &mut usize) -> String {
    let name = format!("__pipe_{counter}");
    *counter += 1;
    name
}

fn from_ref(cte_name: &str, alias: Option<&str>) -> String {
    if let Some(a) = alias {
        format!("{cte_name} AS {a}")
    } else {
        cte_name.to_string()
    }
}

fn needs_setop_wrap(rhs: &Query) -> bool {
    !rhs.ctes.is_empty() || !rhs.stages.is_empty()
}

fn wrap_setop_branch(rhs: &Query, rhs_lowered: &str) -> String {
    let trimmed = rhs_lowered.trim();
    if needs_setop_wrap(rhs) {
        format!("SELECT * FROM ({trimmed})")
    } else {
        trimmed.to_string()
    }
}

fn render_with_ctes(
    recursive: bool,
    ctes: &[(String, String)],
    outer: &str,
    pretty: bool,
) -> String {
    if ctes.is_empty() {
        return outer.to_string();
    }
    let with_kw = if recursive {
        "WITH RECURSIVE "
    } else {
        "WITH "
    };
    if pretty {
        let mut out = String::from(with_kw);
        for (idx, (name, body)) in ctes.iter().enumerate() {
            if idx > 0 {
                out.push_str(",\n");
            }
            out.push_str(&format!("{name} AS (\n  {}\n)", body.replace('\n', "\n  ")));
        }
        out.push('\n');
        out.push_str(outer);
        out
    } else {
        let defs: Vec<String> = ctes
            .iter()
            .map(|(name, body)| {
                let compact_body = body.split_whitespace().collect::<Vec<_>>().join(" ");
                format!("{name} AS ({compact_body})")
            })
            .collect();
        let compact_outer = outer.split_whitespace().collect::<Vec<_>>().join(" ");
        format!("{with_kw}{} {compact_outer}", defs.join(", "))
    }
}

fn ident_from_col_name(name: &str) -> Ident {
    let valid_unquoted = !name.is_empty()
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if valid_unquoted {
        Ident {
            raw: name.to_string(),
            kind: IdentKind::Unquoted,
            span: Span::default(),
        }
    } else {
        Ident {
            raw: format!("\"{}\"", name.replace('"', "\"\"")),
            kind: IdentKind::DoubleQuoted,
            span: Span::default(),
        }
    }
}

fn select_item_output_ident(item: &SelectItem) -> Option<Ident> {
    if let Some(a) = &item.alias {
        return Some(a.clone());
    }
    if expr_has_star(&item.expr) {
        return None;
    }
    expr_trailing_ident(&item.expr).map(|s| ident_from_col_name(&s))
}

fn select_items_from_cols(cols: &[Ident]) -> Vec<SelectItem> {
    cols.iter()
        .map(|id| {
            let kind = match id.kind {
                IdentKind::Unquoted => ExprTokenKind::Word,
                IdentKind::DoubleQuoted => ExprTokenKind::QuotedIdent,
                IdentKind::BacktickQuoted => ExprTokenKind::BacktickIdent,
            };
            SelectItem {
                expr: SqlExpr {
                    parts: vec![ExprPart::Token(ExprToken {
                        kind,
                        text: id.raw.clone(),
                        span: id.span,
                    })],
                    span: id.span,
                },
                alias: None,
                span: id.span,
            }
        })
        .collect()
}

fn lookup_table_schema(
    parts: &[Ident],
    schemas: &BTreeMap<String, Vec<String>>,
) -> Option<Vec<Ident>> {
    if schemas.is_empty() || parts.is_empty() {
        return None;
    }
    let qualified = parts
        .iter()
        .map(|p| p.unquoted_name().to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join(".");
    let cols = schemas.get(&qualified).or_else(|| {
        let last = parts.last()?.unquoted_name().to_ascii_lowercase();
        schemas.get(&last)
    })?;
    Some(cols.iter().map(|c| ident_from_col_name(c)).collect())
}

fn update_columns_after_stage(current: Option<Vec<Ident>>, op: &PipeOp) -> Option<Vec<Ident>> {
    match op {
        PipeOp::Where { .. }
        | PipeOp::OrderBy { .. }
        | PipeOp::Limit { .. }
        | PipeOp::Distinct
        | PipeOp::As { .. }
        | PipeOp::TableSample { .. }
        | PipeOp::Set { .. } => current,
        PipeOp::Drop { columns } => {
            let mut cols = current?;
            let drop_names: std::collections::HashSet<String> = columns
                .iter()
                .map(|c| c.unquoted_name().to_ascii_lowercase())
                .collect();
            cols.retain(|c| !drop_names.contains(&c.unquoted_name().to_ascii_lowercase()));
            Some(cols)
        }
        PipeOp::Rename { renames } => {
            let mut cols = current?;
            let old_names: std::collections::HashSet<String> = renames
                .iter()
                .map(|r| r.old_name.unquoted_name().to_ascii_lowercase())
                .collect();
            cols.retain(|c| !old_names.contains(&c.unquoted_name().to_ascii_lowercase()));
            for r in renames {
                cols.push(r.new_name.clone());
            }
            Some(cols)
        }
        PipeOp::Extend { items } | PipeOp::Window { items } => {
            let mut cols = current?;
            for item in items {
                cols.push(select_item_output_ident(item)?);
            }
            Some(cols)
        }
        PipeOp::Select { items, .. } => items.iter().map(select_item_output_ident).collect(),
        PipeOp::Aggregate { items, group_by } => group_by
            .iter()
            .chain(items.iter())
            .map(select_item_output_ident)
            .collect(),
        PipeOp::Join { .. }
        | PipeOp::SetOp { .. }
        | PipeOp::Call { .. }
        | PipeOp::Pivot { .. }
        | PipeOp::Unpivot { .. } => None,
    }
}
