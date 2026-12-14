use pipesql_core::ast::{PipeOp, PipeStage, Query};
use pipesql_core::{compile, format_sql, parse, CompileOptions, Dialect, PipeDialect};
use proptest::prelude::*;

fn ident_strategy() -> impl Strategy<Value = String> {
    prop::string::string_regex("[a-z][a-z0-9_]{1,8}").expect("valid regex")
}

fn pipe_stage_sql_strategy() -> impl Strategy<Value = String> {
    prop_oneof![
        ident_strategy().prop_map(|c| format!("|> WHERE {c} > 0")),
        (ident_strategy(), ident_strategy())
            .prop_map(|(a, b)| format!("|> SELECT {a}, {b} AS {b}_out")),
        (ident_strategy(), ident_strategy()).prop_map(|(a, b)| format!("|> EXTEND {a} + 1 AS {b}")),
        ident_strategy().prop_map(|c| format!("|> SET {c} = {c} + 1")),
        ident_strategy().prop_map(|c| format!("|> DROP {c}")),
        (ident_strategy(), ident_strategy()).prop_map(|(a, b)| format!("|> RENAME {a} AS {b}")),
        ident_strategy().prop_map(|a| format!("|> AS {a}")),
        (ident_strategy(), ident_strategy())
            .prop_map(|(g, a)| format!("|> AGGREGATE COUNT(*) AS cnt, MAX({a}) AS m GROUP BY {g}")),
        ident_strategy().prop_map(|c| format!("|> ORDER BY {c} DESC")),
        (1usize..100).prop_map(|n| format!("|> LIMIT {n}")),
        Just("|> DISTINCT".to_string()),
        (ident_strategy(), ident_strategy()).prop_map(|(p, o)| {
            format!("|> WINDOW ROW_NUMBER() OVER (PARTITION BY {p} ORDER BY {o} DESC) AS rn")
        }),
        Just("|> TABLESAMPLE (50 PERCENT)".to_string()),
        (ident_strategy(), ident_strategy(), ident_strategy()).prop_map(|(g, k, v)| {
            format!("|> SELECT {g}, {k}, {v}\n|> PIVOT (SUM({v}) FOR {k} IN ('x', 'y'))")
        }),
        (ident_strategy(), ident_strategy())
            .prop_map(|(a, b)| format!("|> UNPIVOT (val FOR col IN ({a}, {b}))")),
        Just("|> CALL my_tvf(1)".to_string()),
        ident_strategy().prop_map(|c| format!("|> LEFT JOIN other_tbl ON other_tbl.id = {c}")),
        Just("|> UNION ALL (FROM other_tbl)".to_string()),
    ]
}

fn pipe_keyword_strategy() -> impl Strategy<Value = &'static str> {
    prop_oneof![
        Just("|>"),
        Just("FROM"),
        Just("SELECT"),
        Just("WHERE"),
        Just("EXTEND"),
        Just("SET"),
        Just("DROP"),
        Just("RENAME"),
        Just("AS"),
        Just("AGGREGATE"),
        Just("GROUP BY"),
        Just("ORDER BY"),
        Just("LIMIT"),
        Just("OFFSET"),
        Just("DISTINCT"),
        Just("JOIN"),
        Just("UNION"),
        Just("INTERSECT"),
        Just("EXCEPT"),
        Just("WINDOW"),
        Just("OVER"),
        Just("TABLESAMPLE"),
        Just("PIVOT"),
        Just("UNPIVOT"),
        Just("CALL"),
        Just("WITH"),
        Just("("),
        Just(")"),
        Just(","),
        Just("'str'"),
        Just("\"id\""),
        Just("`bt`"),
        Just("-- cmt\n"),
        Just("/* c */"),
        Just("tbl"),
    ]
}

fn pipe_query_strategy() -> impl Strategy<Value = String> {
    (
        ident_strategy(),
        prop::collection::vec(pipe_stage_sql_strategy(), 0..5),
    )
        .prop_map(|(tbl, stages)| {
            if stages.is_empty() {
                format!("FROM {tbl}")
            } else {
                format!("FROM {tbl}\n{}", stages.join("\n"))
            }
        })
}

fn strip_spans_stages(stages: &[PipeStage]) -> Vec<String> {
    stages
        .iter()
        .map(|s| match &s.op {
            PipeOp::Where { .. } => "WHERE".into(),
            PipeOp::Select { distinct, items } => format!("SELECT({distinct},{})", items.len()),
            PipeOp::Extend { items } => format!("EXTEND({})", items.len()),
            PipeOp::Set { assignments } => format!("SET({})", assignments.len()),
            PipeOp::Drop { columns } => format!("DROP({})", columns.len()),
            PipeOp::Rename { renames } => format!("RENAME({})", renames.len()),
            PipeOp::As { alias } => format!("AS({})", alias.raw),
            PipeOp::Aggregate { items, group_by } => {
                format!("AGG({},{})", items.len(), group_by.len())
            }
            PipeOp::OrderBy { items } => format!("ORDER({})", items.len()),
            PipeOp::Limit { count, offset } => {
                format!("LIMIT({},{})", count.is_some(), offset.is_some())
            }
            PipeOp::Distinct => "DISTINCT".into(),
            PipeOp::Join { .. } => "JOIN".into(),
            PipeOp::SetOp { op, .. } => format!("SETOP({op:?})"),
            PipeOp::Window { items } => format!("WINDOW({})", items.len()),
            PipeOp::TableSample { .. } => "TABLESAMPLE".into(),
            PipeOp::Call { .. } => "CALL".into(),
            PipeOp::Pivot { .. } => "PIVOT".into(),
            PipeOp::Unpivot { .. } => "UNPIVOT".into(),
        })
        .collect()
}

fn strip_query_shape(q: &Query) -> (bool, usize, Vec<String>, bool) {
    (
        q.with_recursive,
        q.ctes.len(),
        strip_spans_stages(&q.stages),
        q.trailing_semicolon,
    )
}

proptest! {
    #[test]
    fn proptest_lexer_and_parser_never_panic_on_arbitrary_input(input in "\\PC{0,256}") {
        let _ = pipesql_core::lexer::tokenize(&input);
        let _ = parse(&input);
        let _ = format_sql(&input);
        let _ = compile(&input, &CompileOptions::default());
    }

    #[test]
    fn proptest_parser_never_panics_on_pipe_flavored_garbage(
        tokens in prop::collection::vec(pipe_keyword_strategy(), 1..40)
    ) {
        let sql = tokens.join(" ");
        let _ = pipesql_core::lexer::tokenize(&sql);
        let _ = parse(&sql);
        let _ = format_sql(&sql);
        for pipe_dialect in [PipeDialect::Databricks, PipeDialect::GoogleSql] {
            let _ = pipesql_core::check(&sql, pipe_dialect);
            for dialect in [Dialect::DataFusion, Dialect::DuckDb, Dialect::Ansi] {
                let _ = compile(
                    &sql,
                    &CompileOptions {
                        dialect,
                        source_dialect: pipe_dialect,
                        pretty: true,
                    },
                );
            }
        }
    }

    #[test]
    fn proptest_formatter_is_idempotent_and_preserves_ast(sql in pipe_query_strategy()) {
        let parsed1 = parse(&sql).expect("generated pipe query must parse");
        let fmt1 = format_sql(&sql).expect("must format");
        let fmt2 = format_sql(&fmt1).expect("re-format must succeed");
        prop_assert_eq!(&fmt1, &fmt2);

        let parsed2 = parse(&fmt1).expect("formatted query must reparse");
        prop_assert_eq!(strip_query_shape(&parsed1), strip_query_shape(&parsed2));

        // Lowering under GoogleSql must succeed for all generated stages.
        for dialect in [Dialect::DataFusion, Dialect::DuckDb, Dialect::Ansi] {
            let lowered = compile(
                &fmt1,
                &CompileOptions {
                    dialect,
                    source_dialect: PipeDialect::GoogleSql,
                    pretty: true,
                },
            );
            prop_assert!(lowered.is_ok(), "lowering failed for {dialect:?}: {lowered:?}");
        }

        let formatted_script = pipesql_core::format_script(&fmt1).expect("format_script must succeed");
        prop_assert_eq!(&formatted_script, &fmt1);

        let (rewritten, _count) = pipesql_core::rewrite_sql(&fmt1, PipeDialect::Databricks)
            .expect("rewrite_sql must succeed");
        prop_assert!(
            pipesql_core::check(&rewritten, PipeDialect::Databricks).is_ok(),
            "rewritten query must pass Databricks check:\n{rewritten}"
        );
        let (_, second_count) = pipesql_core::rewrite_sql(&rewritten, PipeDialect::Databricks)
            .expect("rewrite must be idempotent");
        prop_assert_eq!(second_count, 0);
    }
}
