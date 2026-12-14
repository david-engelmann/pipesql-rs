use pipesql_core::{compile, CompileOptions, Dialect, PipeDialect};

fn compile_for(sql: &str, dialect: Dialect) -> String {
    compile(
        sql,
        &CompileOptions {
            dialect,
            source_dialect: PipeDialect::GoogleSql,
            pretty: true,
        },
    )
    .expect("compile should succeed")
}

#[test]
fn snapshot_core_pipeline_datafusion() {
    let sql = "FROM events\n|> WHERE status = 'DENY' AND latency_ms > 50\n|> EXTEND latency_ms / 1000.0 AS latency_sec\n|> AGGREGATE COUNT(*) AS denials, AVG(latency_sec) AS avg_sec GROUP BY agent_id\n|> ORDER BY denials DESC\n|> LIMIT 10";
    let compiled = compile_for(sql, Dialect::DataFusion);
    assert_eq!(
        compiled,
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
),
__pipe_1 AS (
  SELECT * FROM __pipe_0 AS events WHERE status = 'DENY' AND latency_ms > 50
),
__pipe_2 AS (
  SELECT *, latency_ms / 1000.0 AS latency_sec FROM __pipe_1 AS events
),
__pipe_3 AS (
  SELECT agent_id, COUNT(*) AS denials, AVG(latency_sec) AS avg_sec FROM __pipe_2 AS events GROUP BY agent_id
)
SELECT * FROM __pipe_3 ORDER BY denials DESC LIMIT 10"
    );
}

#[test]
fn snapshot_set_all_dialects() {
    let sql = "FROM events |> SET latency_ms = latency_ms * 2, status = LOWER(status)";
    assert_eq!(
        compile_for(sql, Dialect::DataFusion),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
)
SELECT * REPLACE (latency_ms * 2 AS latency_ms, LOWER(status) AS status) FROM __pipe_0 AS events"
    );
    assert_eq!(
        compile_for(sql, Dialect::DuckDb),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
)
SELECT * REPLACE (latency_ms * 2 AS latency_ms, LOWER(status) AS status) FROM __pipe_0 AS events"
    );
    assert_eq!(
        compile_for(sql, Dialect::Ansi),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
)
SELECT * EXCEPT (latency_ms, status), latency_ms * 2 AS latency_ms, LOWER(status) AS status FROM __pipe_0 AS events"
    );
}

#[test]
fn snapshot_drop_all_dialects() {
    let sql = "FROM events |> DROP ts_epoch, region";
    assert_eq!(
        compile_for(sql, Dialect::DataFusion),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
)
SELECT * EXCLUDE (ts_epoch, region) FROM __pipe_0 AS events"
    );
    assert_eq!(
        compile_for(sql, Dialect::DuckDb),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
)
SELECT * EXCLUDE (ts_epoch, region) FROM __pipe_0 AS events"
    );
    assert_eq!(
        compile_for(sql, Dialect::Ansi),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
)
SELECT * EXCEPT (ts_epoch, region) FROM __pipe_0 AS events"
    );
}

#[test]
fn snapshot_rename_all_dialects() {
    let sql = "FROM events |> RENAME latency_ms AS lat_ms, status AS outcome";
    assert_eq!(
        compile_for(sql, Dialect::DataFusion),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
)
SELECT * EXCLUDE (latency_ms, status), latency_ms AS lat_ms, status AS outcome FROM __pipe_0 AS events"
    );
    assert_eq!(
        compile_for(sql, Dialect::DuckDb),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
)
SELECT * RENAME (latency_ms AS lat_ms, status AS outcome) FROM __pipe_0 AS events"
    );
    assert_eq!(
        compile_for(sql, Dialect::Ansi),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
)
SELECT * EXCEPT (latency_ms, status), latency_ms AS lat_ms, status AS outcome FROM __pipe_0 AS events"
    );
}

#[test]
fn snapshot_as_join_where_select_fusion() {
    let sql = "FROM events |> AS e |> JOIN agents AS a ON e.agent_id = a.agent_id |> WHERE a.active = true |> SELECT e.event_id, a.team";
    assert_eq!(
        compile_for(sql, Dialect::DataFusion),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
)
SELECT e.event_id, a.team FROM __pipe_0 AS e INNER JOIN agents AS a ON e.agent_id = a.agent_id WHERE (a.active = true)"
    );
}

#[test]
fn snapshot_window_and_where() {
    let sql = "FROM events |> WINDOW ROW_NUMBER() OVER (PARTITION BY agent_id ORDER BY latency_ms DESC) AS rn |> WHERE rn = 1";
    assert_eq!(
        compile_for(sql, Dialect::DataFusion),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
),
__pipe_1 AS (
  SELECT *, ROW_NUMBER() OVER (PARTITION BY agent_id ORDER BY latency_ms DESC) AS rn FROM __pipe_0 AS events
)
SELECT * FROM __pipe_1 AS events WHERE rn = 1"
    );
}

#[test]
fn snapshot_union_and_except() {
    let sql = "FROM events |> SELECT agent_id |> UNION ALL (FROM agents |> SELECT agent_id)";
    assert_eq!(
        compile_for(sql, Dialect::DataFusion),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
),
__pipe_1 AS (
  SELECT agent_id FROM __pipe_0 AS events
)
SELECT * FROM __pipe_1 UNION ALL SELECT * FROM (WITH __pipe_2 AS (
  SELECT * FROM agents
)
SELECT agent_id FROM __pipe_2 AS agents)"
    );
}

#[test]
fn snapshot_tablesample_per_dialect() {
    let sql = "FROM events |> TABLESAMPLE SYSTEM (10 PERCENT) REPEATABLE (7)";
    assert_eq!(
        compile_for(sql, Dialect::DataFusion),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
)
SELECT * FROM __pipe_0 AS events WHERE random() < (10 / 100.0)"
    );
    assert_eq!(
        compile_for(sql, Dialect::DuckDb),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
)
SELECT * FROM __pipe_0 AS events TABLESAMPLE SYSTEM (10 PERCENT) REPEATABLE (7)"
    );
    assert_eq!(
        compile_for(sql, Dialect::Ansi),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
)
SELECT * FROM __pipe_0 AS events TABLESAMPLE SYSTEM (10 PERCENT) REPEATABLE (7)"
    );
}

#[test]
fn snapshot_tablesample_rows_datafusion() {
    let sql = "FROM events |> TABLESAMPLE (5 ROWS)";
    assert_eq!(
        compile_for(sql, Dialect::DataFusion),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
)
SELECT * FROM __pipe_0 AS events ORDER BY random() LIMIT 5"
    );
}

#[test]
fn snapshot_call_per_dialect() {
    let sql = "FROM events |> CALL my_tvf(42, 'x') AS out_tbl";
    assert_eq!(
        compile_for(sql, Dialect::DataFusion),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
)
SELECT * FROM my_tvf(__pipe_0, 42, 'x') AS out_tbl"
    );
    assert_eq!(
        compile_for(sql, Dialect::DuckDb),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
)
SELECT * FROM my_tvf((SELECT * FROM __pipe_0), 42, 'x') AS out_tbl"
    );
    assert_eq!(
        compile_for(sql, Dialect::Ansi),
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
)
SELECT * FROM my_tvf(TABLE __pipe_0, 42, 'x') AS out_tbl"
    );
}

#[test]
fn snapshot_ctes_and_nested_subquery() {
    let sql = "WITH base AS (FROM events |> WHERE latency_ms > 20) FROM base |> WHERE agent_id IN (FROM agents |> WHERE active = true |> SELECT agent_id)";
    let out = compile_for(sql, Dialect::DataFusion);
    assert!(out.contains("base AS ("));
    assert!(out.contains("WHERE agent_id IN (WITH __pipe_2 AS ("));
}

#[test]
fn snapshot_compact_mode_single_line() {
    let out = compile(
        "FROM events |> WHERE status = 'DENY' |> LIMIT 5",
        &CompileOptions {
            dialect: Dialect::DataFusion,
            source_dialect: PipeDialect::Databricks,
            pretty: false,
        },
    )
    .expect("compile");
    assert!(!out.contains('\n'));
    assert_eq!(
        out,
        "WITH __pipe_0 AS (SELECT * FROM events), __pipe_1 AS (SELECT * FROM __pipe_0 AS events WHERE status = 'DENY') SELECT * FROM __pipe_1 AS events LIMIT 5"
    );
}

#[test]
fn snapshot_backtick_identifiers_converted_for_sql_dialects() {
    let sql = "FROM `my_events` |> SELECT `event_id`, `status`";
    let out = compile_for(sql, Dialect::DataFusion);
    assert!(out.contains("SELECT * FROM \"my_events\""));
    assert!(out.contains("SELECT \"event_id\", \"status\""));
}

#[test]
fn snapshot_distinct_and_select_distinct() {
    let sql = "FROM events |> SELECT agent_id, status |> DISTINCT";
    let out = compile_for(sql, Dialect::DataFusion);
    assert!(out.ends_with("SELECT DISTINCT * FROM __pipe_1"));
}

#[test]
fn snapshot_join_and_aggregate_fusion() {
    let sql = "FROM events |> AS e |> JOIN agents AS a ON e.agent_id = a.agent_id |> WHERE a.active = true |> AGGREGATE COUNT(*) AS cnt GROUP BY a.team";
    let out = compile_for(sql, Dialect::DataFusion);
    assert_eq!(
        out,
        "\
WITH __pipe_0 AS (
  SELECT * FROM events
)
SELECT a.team, COUNT(*) AS cnt FROM __pipe_0 AS e INNER JOIN agents AS a ON e.agent_id = a.agent_id WHERE (a.active = true) GROUP BY a.team"
    );
}

#[test]
fn snapshot_join_variants_semi_anti_cross() {
    let sql = "FROM events |> AS e |> LEFT SEMI JOIN agents AS a ON e.agent_id = a.agent_id";
    assert!(compile_for(sql, Dialect::Ansi)
        .contains("LEFT SEMI JOIN agents AS a ON e.agent_id = a.agent_id"));

    let anti = "FROM events |> AS e |> LEFT ANTI JOIN agents AS a ON e.agent_id = a.agent_id";
    assert!(compile_for(anti, Dialect::DuckDb)
        .contains("LEFT ANTI JOIN agents AS a ON e.agent_id = a.agent_id"));

    let cross = "FROM events |> CROSS JOIN agents";
    assert!(compile_for(cross, Dialect::DataFusion).contains("CROSS JOIN agents"));
}

#[test]
fn snapshot_aggregate_aliased_group_by_and_extend_set_chain() {
    let agg = compile_for(
        "FROM events |> AGGREGATE COUNT(*) AS n GROUP BY LOWER(region) AS region_lc",
        Dialect::Ansi,
    );
    assert!(agg.contains("SELECT LOWER(region) AS region_lc, COUNT(*) AS n FROM __pipe_0 AS events GROUP BY LOWER(region)"));

    let chain = compile_for(
        "FROM events |> EXTEND latency_ms * 2 AS doubled |> SET doubled = doubled + 1",
        Dialect::DataFusion,
    );
    assert!(chain.contains("SELECT *, latency_ms * 2 AS doubled FROM __pipe_0 AS events"));
    assert!(chain.contains("SELECT * REPLACE (doubled + 1 AS doubled) FROM __pipe_1 AS events"));
}

#[test]
fn snapshot_with_recursive_cte() {
    let out = compile_for(
        "WITH RECURSIVE nums AS (SELECT 1 AS n UNION ALL SELECT n + 1 FROM nums WHERE n < 3) FROM nums |> WHERE n > 1",
        Dialect::DataFusion,
    );
    assert!(out.starts_with("WITH RECURSIVE nums AS ("));
}

#[test]
fn snapshot_join_subquery_with_group_by_followed_by_where_and_select() {
    let sql = "FROM agents |> AS a |> LEFT JOIN (FROM orders |> AGGREGATE SUM(amount) AS total_amt GROUP BY agent_id) AS o ON a.agent_id = o.agent_id |> WHERE a.active = true |> SELECT a.agent_id, COALESCE(o.total_amt, 0.0) AS spend";
    let out = compile_for(sql, Dialect::DataFusion);
    assert!(
        out.ends_with("ON a.agent_id = o.agent_id WHERE (a.active = true)"),
        "WHERE must stay on the outer query, got:\n{out}"
    );
    assert!(
        !out.contains("GROUP BY agent_id WHERE"),
        "WHERE must never be injected inside joined subquery GROUP BY, got:\n{out}"
    );
}

#[test]
fn snapshot_pivot_and_unpivot_dialects() {
    let pivot_sql = "FROM orders |> SELECT agent_id, category, amount |> PIVOT (SUM(amount) FOR category IN ('compute', 'gpu'))";
    let df_pivot = compile_for(pivot_sql, Dialect::DataFusion);
    assert!(df_pivot.contains("SUM(CASE WHEN category = 'compute' THEN amount END) AS \"compute\""));
    assert!(df_pivot.contains("GROUP BY agent_id"));
    let duck_pivot = compile_for(pivot_sql, Dialect::DuckDb);
    assert!(duck_pivot.contains("PIVOT (SUM(amount) FOR category IN ('compute', 'gpu'))"));

    let unpivot_sql = "FROM metrics |> UNPIVOT (val FOR metric_name IN (score, retries))";
    let df_unpivot = compile_for(unpivot_sql, Dialect::DataFusion);
    assert!(df_unpivot
        .contains("SELECT * EXCLUDE (score, retries), 'score' AS metric_name, score AS val"));
    assert!(df_unpivot.contains("UNION ALL"));
    let ansi_unpivot = compile_for(unpivot_sql, Dialect::Ansi);
    assert!(ansi_unpivot.contains("UNPIVOT (val FOR metric_name IN (score, retries))"));

    let join_pivot_sql = "FROM aa |> LEFT JOIN other_tbl ON other_tbl.id = a_ |> SELECT g, k, v |> PIVOT (SUM(v) FOR k IN ('x', 'y'))";
    let df_join_pivot = compile_for(join_pivot_sql, Dialect::DataFusion);
    assert!(df_join_pivot.contains("LEFT JOIN other_tbl ON other_tbl.id = a_"));
    assert!(df_join_pivot.contains("SUM(CASE WHEN k = 'x' THEN v END) AS \"x\""));
    assert!(
        compile_for(join_pivot_sql, Dialect::DuckDb).contains("PIVOT (SUM(v) FOR k IN ('x', 'y'))")
    );
    assert!(
        compile_for(join_pivot_sql, Dialect::Ansi).contains("PIVOT (SUM(v) FOR k IN ('x', 'y'))")
    );
}

#[test]
fn validate_databricks_rejects_googlesql_only_operators_with_spans() {
    for bad_sql in [
        "FROM events |> DISTINCT",
        "FROM events |> RENAME latency_ms AS lat_ms",
        "FROM events |> WINDOW ROW_NUMBER() OVER (ORDER BY event_id) AS rn",
        "FROM events |> UNION ALL (FROM a), (FROM b)",
        "WITH c AS (FROM events |> RENAME status AS s) FROM c",
        "FROM events |> WHERE agent_id IN (FROM agents |> DISTINCT)",
    ] {
        let err = pipesql_core::check(bad_sql, PipeDialect::Databricks).unwrap_err();
        let report = miette::Report::new(err);
        let msg = format!("{report:?}");
        assert!(
            msg.contains("unsupported_in_dialect"),
            "missing code in: {msg}"
        );
        assert!(pipesql_core::check(bad_sql, PipeDialect::GoogleSql).is_ok());

        let (rewritten, count) =
            pipesql_core::rewrite_sql(bad_sql, PipeDialect::Databricks).expect("rewrite");
        assert!(count > 0, "expected rewrite count > 0 for {bad_sql}");
        assert!(
            pipesql_core::check(&rewritten, PipeDialect::Databricks).is_ok(),
            "rewritten SQL failed Databricks check:\n{rewritten}"
        );
        let (again, second_count) =
            pipesql_core::rewrite_sql(&rewritten, PipeDialect::Databricks).expect("idempotent");
        assert_eq!(second_count, 0);
        assert_eq!(again, rewritten);
    }
}

#[test]
fn compile_with_schemas_lowers_direct_pivot_in_datafusion() {
    let mut schemas = std::collections::BTreeMap::new();
    schemas.insert(
        "orders".to_string(),
        vec![
            "order_id".to_string(),
            "agent_id".to_string(),
            "category".to_string(),
            "amount".to_string(),
        ],
    );
    let direct = "FROM orders |> WHERE amount > 0 |> DROP order_id |> PIVOT (SUM(amount) FOR category IN ('compute', 'gpu'))";
    let compiled = pipesql_core::compile_with_schemas(
        direct,
        &CompileOptions {
            dialect: Dialect::DataFusion,
            source_dialect: PipeDialect::Databricks,
            pretty: true,
        },
        &schemas,
    )
    .expect("compile direct pivot with schema");
    assert!(compiled.contains("SUM(CASE WHEN category = 'compute' THEN amount END) AS \"compute\""));
    assert!(compiled.contains("GROUP BY agent_id"));
    assert!(!compiled.contains("GROUP BY order_id"));
}
