use miette::Diagnostic;
use pipesql_core::ast::{PipeOp, QueryBase, SampleUnit, SetOpKind, SetQuantifier};
use pipesql_core::lexer::{tokenize, TokenKind};
use pipesql_core::{format_sql, parse, ParseError};

#[test]
fn lexer_tracks_byte_and_line_column_spans() {
    let sql = "FROM events\n|> WHERE status = 'DENY'\n";
    let tokens = tokenize(sql).expect("should tokenize");
    assert_eq!(tokens[0].kind, TokenKind::Word("FROM".into()));
    assert_eq!(tokens[0].span.start, 0);
    assert_eq!(tokens[0].span.end, 4);
    assert_eq!(tokens[0].span.start_pos.line, 1);
    assert_eq!(tokens[0].span.start_pos.column, 1);

    let pipe = tokens
        .iter()
        .find(|t| t.kind == TokenKind::Pipe)
        .expect("pipe token");
    assert_eq!(pipe.span.start_pos.line, 2);
    assert_eq!(pipe.span.start_pos.column, 1);

    let str_tok = tokens
        .iter()
        .find(|t| matches!(t.kind, TokenKind::StringLit(_)))
        .expect("string token");
    assert_eq!(str_tok.kind, TokenKind::StringLit("'DENY'".into()));
    assert_eq!(str_tok.span.start_pos.line, 2);
}

#[test]
fn lexer_handles_escaped_quotes_backticks_and_scientific_numbers() {
    let sql = "FROM `my``table` |> WHERE name = 'it''s' AND val >= 1.5e-3 AND col != \"a\"\"b\"";
    let tokens = tokenize(sql).expect("should tokenize");
    assert!(tokens
        .iter()
        .any(|t| matches!(&t.kind, TokenKind::BacktickIdent(s) if s == "`my``table`")));
    assert!(tokens
        .iter()
        .any(|t| matches!(&t.kind, TokenKind::StringLit(s) if s == "'it''s'")));
    assert!(tokens
        .iter()
        .any(|t| matches!(&t.kind, TokenKind::NumberLit(s) if s == "1.5e-3")));
    assert!(tokens
        .iter()
        .any(|t| matches!(&t.kind, TokenKind::Operator(s) if s == "!=")));
    assert!(tokens
        .iter()
        .any(|t| matches!(&t.kind, TokenKind::QuotedIdent(s) if s == "\"a\"\"b\"")));
}

#[test]
fn lexer_reports_empty_input() {
    let err = parse("   \n-- only comment\n/* block */").unwrap_err();
    assert!(matches!(err, ParseError::EmptyInput));
}

#[test]
fn lexer_reports_unterminated_string_with_miette_code() {
    let err = parse("FROM events |> WHERE status = 'DENY").unwrap_err();
    assert!(matches!(err, ParseError::UnterminatedString { .. }));
    assert_eq!(
        err.code().map(|c| c.to_string()),
        Some("pipesql::lex::unterminated_string".to_string())
    );
}

#[test]
fn lexer_reports_unterminated_backtick_and_comment() {
    let err1 = parse("FROM `events").unwrap_err();
    assert!(matches!(err1, ParseError::UnterminatedIdent { .. }));

    let err2 = parse("/* unclosed FROM events").unwrap_err();
    assert!(matches!(err2, ParseError::UnterminatedComment { .. }));
}

#[test]
fn parser_rejects_unknown_pipe_operator_with_suggestion() {
    let err = parse("FROM events |> FILTER status = 'DENY'").unwrap_err();
    match &err {
        ParseError::UnknownPipeOperator { operator, help, .. } => {
            assert_eq!(operator, "FILTER");
            assert!(help.as_deref().unwrap_or("").contains("WHERE"));
        }
        other => panic!("unexpected error variant: {other:?}"),
    }
}

#[test]
fn parser_handles_from_base_and_core_pipeline() {
    let q = parse(
        "FROM events
         |> WHERE status = 'DENY' AND latency_ms > 50
         |> EXTEND latency_ms / 1000.0 AS latency_sec
         |> AGGREGATE COUNT(*) AS denials, AVG(latency_sec) AS avg_sec GROUP BY agent_id
         |> ORDER BY denials DESC
         |> LIMIT 10",
    )
    .expect("parse");
    assert!(matches!(q.base, QueryBase::From(_)));
    assert_eq!(q.stages.len(), 5);
    assert!(matches!(q.stages[0].op, PipeOp::Where { .. }));
    assert!(matches!(q.stages[1].op, PipeOp::Extend { .. }));
    assert!(matches!(q.stages[2].op, PipeOp::Aggregate { .. }));
    assert!(matches!(q.stages[3].op, PipeOp::OrderBy { .. }));
    assert!(matches!(q.stages[4].op, PipeOp::Limit { .. }));
}

#[test]
fn parser_handles_select_and_extend_with_implicit_and_explicit_aliases() {
    let q = parse("FROM t |> SELECT a, b + 1 total, c AS c_out |> EXTEND c_out * 2 doubled")
        .expect("parse");
    match &q.stages[0].op {
        PipeOp::Select { distinct, items } => {
            assert!(!distinct);
            assert_eq!(items.len(), 3);
            assert!(items[0].alias.is_none());
            assert_eq!(
                items[1].alias.as_ref().map(|a| a.raw.as_str()),
                Some("total")
            );
            assert_eq!(
                items[2].alias.as_ref().map(|a| a.raw.as_str()),
                Some("c_out")
            );
        }
        other => panic!("expected Select, got {other:?}"),
    }
}

#[test]
fn parser_handles_set_drop_rename_as_distinct() {
    let q = parse(
        "FROM events AS e
         |> SET latency_ms = latency_ms * 2, region = UPPER(region)
         |> DROP ts_epoch
         |> RENAME latency_ms AS lat_ms, status new_status
         |> AS renamed_events
         |> DISTINCT",
    )
    .expect("parse");
    assert_eq!(q.stages.len(), 5);
    assert!(matches!(&q.stages[0].op, PipeOp::Set { assignments } if assignments.len() == 2));
    assert!(matches!(&q.stages[1].op, PipeOp::Drop { columns } if columns.len() == 1));
    assert!(matches!(&q.stages[2].op, PipeOp::Rename { renames } if renames.len() == 2));
    assert!(matches!(&q.stages[3].op, PipeOp::As { alias } if alias.raw == "renamed_events"));
    assert!(matches!(&q.stages[4].op, PipeOp::Distinct));
}

#[test]
fn parser_handles_aggregate_without_group_by_and_group_only_aggregate() {
    let q1 = parse("FROM events |> AGGREGATE COUNT(*) AS n, SUM(latency_ms) AS total").expect("p1");
    match &q1.stages[0].op {
        PipeOp::Aggregate { items, group_by } => {
            assert_eq!(items.len(), 2);
            assert!(group_by.is_empty());
        }
        other => panic!("unexpected {other:?}"),
    }

    let q2 = parse("FROM events |> AGGREGATE GROUP BY region, status").expect("p2");
    match &q2.stages[0].op {
        PipeOp::Aggregate { items, group_by } => {
            assert!(items.is_empty());
            assert_eq!(group_by.len(), 2);
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn parser_handles_limit_offset_and_standalone_offset() {
    let q =
        parse("FROM events |> ORDER BY event_id ASC NULLS LAST |> LIMIT 5 OFFSET 2 |> OFFSET 1")
            .expect("parse");
    assert!(matches!(
        &q.stages[1].op,
        PipeOp::Limit {
            count: Some(_),
            offset: Some(_)
        }
    ));
    assert!(matches!(
        &q.stages[2].op,
        PipeOp::Limit {
            count: None,
            offset: Some(_)
        }
    ));
}

#[test]
fn parser_handles_all_join_variants_and_using() {
    let q = parse(
        "FROM events AS e
         |> LEFT OUTER JOIN agents AS a ON e.agent_id = a.agent_id
         |> INNER JOIN regions USING (region)",
    )
    .expect("parse");
    assert_eq!(q.stages.len(), 2);
    assert!(matches!(&q.stages[0].op, PipeOp::Join { .. }));
    assert!(matches!(&q.stages[1].op, PipeOp::Join { .. }));
}

#[test]
fn parser_handles_set_operations_with_multiple_branches() {
    let q = parse(
        "FROM a
         |> UNION ALL BY NAME (FROM b |> WHERE x > 0), (FROM c)
         |> EXCEPT DISTINCT (FROM d)",
    )
    .expect("parse");
    match &q.stages[0].op {
        PipeOp::SetOp {
            op,
            quantifier,
            by_name,
            queries,
        } => {
            assert_eq!(*op, SetOpKind::Union);
            assert_eq!(*quantifier, SetQuantifier::All);
            assert!(*by_name);
            assert_eq!(queries.len(), 2);
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(matches!(
        &q.stages[1].op,
        PipeOp::SetOp {
            op: SetOpKind::Except,
            quantifier: SetQuantifier::Distinct,
            ..
        }
    ));
}

#[test]
fn parser_handles_window_tablesample_and_call() {
    let q = parse(
        "FROM events
         |> WINDOW ROW_NUMBER() OVER (PARTITION BY agent_id ORDER BY latency_ms DESC) AS rn
         |> TABLESAMPLE SYSTEM (10 PERCENT) REPEATABLE (42)
         |> CALL ml.predict(model_id, 0.5) AS preds",
    )
    .expect("parse");
    assert!(matches!(&q.stages[0].op, PipeOp::Window { items } if items.len() == 1));
    assert!(matches!(
        &q.stages[1].op,
        PipeOp::TableSample {
            method: Some(_),
            unit: SampleUnit::Percent,
            repeatable: Some(_),
            ..
        }
    ));
    assert!(matches!(
        &q.stages[2].op,
        PipeOp::Call {
            function,
            args,
            alias: Some(_)
        } if function.len() == 2 && args.len() == 2
    ));
}

#[test]
fn parser_handles_ctes_and_nested_pipe_subqueries() {
    let q = parse(
        "WITH denied AS (
            FROM events |> WHERE status = 'DENY'
         )
         FROM denied
         |> WHERE agent_id IN (FROM agents |> WHERE active = true |> SELECT agent_id)",
    )
    .expect("parse");
    assert_eq!(q.ctes.len(), 1);
    assert_eq!(q.ctes[0].name.raw, "denied");
    assert_eq!(q.stages.len(), 1);
}

#[test]
fn parser_handles_standard_select_base_followed_by_pipes() {
    let q = parse("SELECT id, amount FROM orders WHERE amount > 10 |> EXTEND amount * 1.1 AS gross |> LIMIT 5")
        .expect("parse");
    assert!(matches!(q.base, QueryBase::Select(_)));
    assert_eq!(q.stages.len(), 2);
}

#[test]
fn formatter_is_idempotent_and_preserves_comments() {
    let raw = "-- header comment\nfrom events\n-- filter denials\n|> where status = 'DENY'\n|> select event_id, agent_id;\n";
    let formatted1 = format_sql(raw).expect("fmt1");
    let formatted2 = format_sql(&formatted1).expect("fmt2");
    assert_eq!(formatted1, formatted2);
    assert!(formatted1.contains("-- header comment"));
    assert!(formatted1.contains("-- filter denials"));
    assert!(formatted1.contains("FROM events"));
    assert!(formatted1.contains("|> WHERE status = 'DENY'"));
    assert!(formatted1.contains("|> SELECT event_id, agent_id;"));
}

#[test]
fn parser_handles_select_distinct_and_array_subscripts() {
    let q = parse("FROM t |> SELECT DISTINCT arr[1], COALESCE(a, b) AS x").expect("parse");
    match &q.stages[0].op {
        PipeOp::Select { distinct, items } => {
            assert!(*distinct);
            assert_eq!(items.len(), 2);
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn parser_handles_inline_joins_in_from_clause() {
    let q =
        parse("FROM events e JOIN agents a ON e.agent_id = a.agent_id |> WHERE a.active = true")
            .expect("parse");
    match &q.base {
        QueryBase::From(from) => {
            assert_eq!(from.alias.as_ref().map(|a| a.raw.as_str()), Some("e"));
            assert_eq!(from.joins.len(), 1);
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn parser_handles_case_expression_without_misinterpreting_end_as_alias() {
    let q = parse("FROM events |> EXTEND CASE WHEN latency_ms > 100 THEN 'slow' ELSE 'fast' END")
        .expect("parse");
    match &q.stages[0].op {
        PipeOp::Extend { items } => {
            assert_eq!(items.len(), 1);
            assert!(items[0].alias.is_none());
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn diagnostics_render_with_miette_source_snippet() {
    let err = parse("FROM events\n|> SORT latency_ms DESC").unwrap_err();
    let report = miette::Report::new(err);
    let rendered = format!("{report:?}");
    assert!(rendered.contains("unknown pipe operator"));
    assert!(rendered.contains("ORDER BY"));
}

#[test]
fn parser_handles_with_recursive_cte() {
    let q = parse(
        "WITH RECURSIVE nums AS (SELECT 1 AS n UNION ALL SELECT n + 1 FROM nums WHERE n < 3)
         FROM nums
         |> WHERE n >= 2",
    )
    .expect("parse recursive");
    assert!(q.with_recursive);
    assert_eq!(q.ctes.len(), 1);
    assert_eq!(q.stages.len(), 1);
}

#[test]
fn parser_handles_aggregate_with_aliased_group_by_expr() {
    let q = parse("FROM events |> AGGREGATE COUNT(*) AS cnt GROUP BY LOWER(region) AS region_lc")
        .expect("parse agg alias");
    match &q.stages[0].op {
        PipeOp::Aggregate { items, group_by } => {
            assert_eq!(items.len(), 1);
            assert_eq!(group_by.len(), 1);
            assert_eq!(
                group_by[0].alias.as_ref().map(|a| a.raw.as_str()),
                Some("region_lc")
            );
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn formatter_preserves_trailing_eof_comments_idempotently() {
    let raw = "from events |> where status = 'DENY'; -- end of query\n-- trailing note";
    let fmt1 = format_sql(raw).expect("fmt1");
    let fmt2 = format_sql(&fmt1).expect("fmt2");
    assert_eq!(fmt1, fmt2);
    assert!(fmt1.contains("-- end of query"));
    assert!(fmt1.contains("-- trailing note"));
}

#[test]
fn script_parse_format_and_check_handle_multi_statement_files() {
    let script = "from a |> where x = 1;\n-- second query\nfrom b |> rename c as d;";
    let queries = pipesql_core::parse_script(script).expect("parse script");
    assert_eq!(queries.len(), 2);

    let formatted = pipesql_core::format_script(script).expect("format script");
    let formatted_twice = pipesql_core::format_script(&formatted).expect("format script 2");
    assert_eq!(formatted, formatted_twice);
    assert!(formatted.contains("-- second query"));

    assert!(pipesql_core::check_script(script, pipesql_core::PipeDialect::Databricks).is_err());
    assert!(pipesql_core::check_script(script, pipesql_core::PipeDialect::GoogleSql).is_ok());

    let (rewritten, count) =
        pipesql_core::rewrite_script(script, pipesql_core::PipeDialect::Databricks)
            .expect("rewrite script");
    assert_eq!(count, 1);
    assert!(pipesql_core::check_script(&rewritten, pipesql_core::PipeDialect::Databricks).is_ok());
}
