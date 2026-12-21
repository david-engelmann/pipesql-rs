//! Deterministic fixture generator and DataFusion + Delta Lake execution test suite.

use datafusion::arrow::array::{
    ArrayRef, BooleanArray, Date32Array, Decimal128Array, Float64Array, Int64Array, StringArray,
    TimestampMicrosecondArray,
};
use datafusion::arrow::datatypes::{DataType, Field, Schema, TimeUnit};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::parquet::arrow::ArrowWriter;
use deltalake::kernel::{DataType as DeltaDataType, PrimitiveType, StructField};
use deltalake::DeltaTable;
use pipesql_exec::LocalEngine;
use serde_json::json;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

fn fixture_data_dir() -> PathBuf {
    workspace_root().join("tests").join("fixtures").join("data")
}

fn events_batch() -> RecordBatch {
    let schema = Arc::new(Schema::new(vec![
        Field::new("event_id", DataType::Int64, false),
        Field::new("agent_id", DataType::Utf8, false),
        Field::new("status", DataType::Utf8, false),
        Field::new("latency_ms", DataType::Int64, false),
        Field::new("region", DataType::Utf8, false),
        Field::new("ts_epoch", DataType::Int64, false),
    ]));
    RecordBatch::try_new(
        schema,
        vec![
            Arc::new(Int64Array::from(vec![
                1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12,
            ])) as ArrayRef,
            Arc::new(StringArray::from(vec![
                "a1", "a1", "a2", "a2", "a3", "a1", "a2", "a3", "a4", "a1", "a2", "a3",
            ])),
            Arc::new(StringArray::from(vec![
                "DENY", "ALLOW", "DENY", "DENY", "ALLOW", "DENY", "ALLOW", "DENY", "DENY", "ALLOW",
                "DENY", "ALLOW",
            ])),
            Arc::new(Int64Array::from(vec![
                120, 15, 80, 200, 30, 60, 25, 90, 40, 10, 150, 45,
            ])),
            Arc::new(StringArray::from(vec![
                "us-east", "us-east", "us-west", "us-west", "eu-west", "us-east", "us-west",
                "eu-west", "ap-south", "us-east", "us-west", "eu-west",
            ])),
            Arc::new(Int64Array::from(vec![
                1700000100, 1700000200, 1700000300, 1700000400, 1700000500, 1700000600, 1700000700,
                1700000800, 1700000900, 1700001000, 1700001100, 1700001200,
            ])),
        ],
    )
    .expect("events batch")
}

fn agents_batch() -> RecordBatch {
    let schema = Arc::new(Schema::new(vec![
        Field::new("agent_id", DataType::Utf8, false),
        Field::new("team", DataType::Utf8, false),
        Field::new("tier", DataType::Utf8, false),
        Field::new("active", DataType::Boolean, false),
    ]));
    RecordBatch::try_new(
        schema,
        vec![
            Arc::new(StringArray::from(vec!["a1", "a2", "a3", "a4"])) as ArrayRef,
            Arc::new(StringArray::from(vec!["sec", "sec", "plat", "ops"])),
            Arc::new(StringArray::from(vec!["gold", "silver", "gold", "bronze"])),
            Arc::new(BooleanArray::from(vec![true, true, false, true])),
        ],
    )
    .expect("agents batch")
}

fn orders_batch() -> RecordBatch {
    let schema = Arc::new(Schema::new(vec![
        Field::new("order_id", DataType::Int64, false),
        Field::new("agent_id", DataType::Utf8, false),
        Field::new("amount", DataType::Float64, false),
        Field::new("category", DataType::Utf8, false),
    ]));
    RecordBatch::try_new(
        schema,
        vec![
            Arc::new(Int64Array::from(vec![
                101, 102, 103, 104, 105, 106, 107, 108,
            ])) as ArrayRef,
            Arc::new(StringArray::from(vec![
                "a1", "a1", "a2", "a3", "a1", "a2", "a4", "a3",
            ])),
            Arc::new(Float64Array::from(vec![
                12.5, 45.0, 30.0, 100.0, 22.5, 15.0, 60.0, 40.0,
            ])),
            Arc::new(StringArray::from(vec![
                "compute", "storage", "compute", "gpu", "network", "storage", "gpu", "compute",
            ])),
        ],
    )
    .expect("orders batch")
}

fn metrics_batch() -> RecordBatch {
    let schema = Arc::new(Schema::new(vec![
        Field::new("metric_id", DataType::Int64, false),
        Field::new("agent_id", DataType::Utf8, false),
        Field::new("score", DataType::Float64, true),
        Field::new("label", DataType::Utf8, true),
        Field::new("retries", DataType::Int64, true),
        Field::new("flagged", DataType::Boolean, true),
    ]));
    RecordBatch::try_new(
        schema,
        vec![
            Arc::new(Int64Array::from(vec![1, 2, 3, 4, 5, 6, 7, 8])) as ArrayRef,
            Arc::new(StringArray::from(vec![
                "a1", "a1", "a2", "a2", "a3", "a3", "a4", "a4",
            ])),
            Arc::new(Float64Array::from(vec![
                Some(95.5),
                None,
                Some(82.0),
                Some(82.0),
                Some(70.25),
                None,
                Some(60.0),
                Some(91.0),
            ])),
            Arc::new(StringArray::from(vec![
                Some("high"),
                Some("missing"),
                Some("mid"),
                None,
                Some("low"),
                None,
                Some("low"),
                Some("high"),
            ])),
            Arc::new(Int64Array::from(vec![
                Some(0),
                Some(3),
                None,
                Some(1),
                Some(2),
                Some(0),
                None,
                Some(1),
            ])),
            Arc::new(BooleanArray::from(vec![
                Some(false),
                Some(true),
                Some(false),
                None,
                Some(true),
                Some(false),
                Some(false),
                None,
            ])),
        ],
    )
    .expect("metrics batch")
}

fn empty_events_batch() -> RecordBatch {
    RecordBatch::new_empty(events_batch().schema())
}

fn typed_data_batch() -> RecordBatch {
    let schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("price", DataType::Decimal128(10, 2), false),
        Field::new("qty", DataType::Int64, false),
        Field::new("event_date", DataType::Date32, false),
        Field::new(
            "event_ts",
            DataType::Timestamp(TimeUnit::Microsecond, Some(Arc::from("UTC"))),
            true,
        ),
    ]));
    let prices = Decimal128Array::from(vec![1050_i128, 2500, 525, 10000, 750])
        .with_precision_and_scale(10, 2)
        .expect("decimal");
    let ts_arr = TimestampMicrosecondArray::from(vec![
        Some(1_767_225_600_000_000_i64),
        Some(1_767_315_600_000_000_i64),
        None,
        Some(1_767_488_400_000_000_i64),
        Some(1_767_574_800_000_000_i64),
    ])
    .with_timezone("UTC");

    RecordBatch::try_new(
        schema,
        vec![
            Arc::new(Int64Array::from(vec![1, 2, 3, 4, 5])) as ArrayRef,
            Arc::new(prices),
            Arc::new(Int64Array::from(vec![2, 1, 4, 1, 3])),
            Arc::new(Date32Array::from(vec![20454, 20455, 20456, 20457, 20458])),
            Arc::new(ts_arr),
        ],
    )
    .expect("typed_data batch")
}

fn write_parquet(path: &Path, batch: &RecordBatch) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create parent");
    }
    let file = File::create(path).expect("create parquet file");
    let mut writer = ArrowWriter::try_new(file, batch.schema(), None).expect("arrow writer");
    writer.write(batch).expect("write batch");
    writer.close().expect("close writer");
}

fn strip_windows_verbatim(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let s = path.to_string_lossy();
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    path
}

async fn write_events_delta(dir: &Path) {
    if dir.exists() {
        std::fs::remove_dir_all(dir).expect("clean delta dir");
    }
    std::fs::create_dir_all(dir).expect("create delta dir");
    let abs = strip_windows_verbatim(std::fs::canonicalize(dir).expect("canonicalize delta dir"));
    let url = url::Url::from_directory_path(&abs).expect("delta dir url");

    let columns = vec![
        StructField::new(
            "event_id",
            DeltaDataType::Primitive(PrimitiveType::Long),
            false,
        ),
        StructField::new(
            "agent_id",
            DeltaDataType::Primitive(PrimitiveType::String),
            false,
        ),
        StructField::new(
            "status",
            DeltaDataType::Primitive(PrimitiveType::String),
            false,
        ),
        StructField::new(
            "latency_ms",
            DeltaDataType::Primitive(PrimitiveType::Long),
            false,
        ),
        StructField::new(
            "region",
            DeltaDataType::Primitive(PrimitiveType::String),
            false,
        ),
        StructField::new(
            "ts_epoch",
            DeltaDataType::Primitive(PrimitiveType::Long),
            false,
        ),
    ];

    let table = DeltaTable::try_from_url(url)
        .await
        .expect("delta table from url")
        .create()
        .with_columns(columns)
        .await
        .expect("create delta table");

    table
        .write(vec![events_batch()])
        .await
        .expect("write delta batch");
}

static SEEDED: tokio::sync::OnceCell<PathBuf> = tokio::sync::OnceCell::const_new();

async fn ensure_seeded_fixtures() -> PathBuf {
    SEEDED
        .get_or_init(|| async {
            let dir = fixture_data_dir();
            let events_pq = dir.join("events.parquet");
            let agents_pq = dir.join("agents.parquet");
            let orders_pq = dir.join("orders.parquet");
            let metrics_pq = dir.join("metrics.parquet");
            let empty_events_pq = dir.join("empty_events.parquet");
            let typed_data_pq = dir.join("typed_data.parquet");
            let events_delta = dir.join("events_delta");

            if !events_pq.exists() {
                write_parquet(&events_pq, &events_batch());
            }
            if !agents_pq.exists() {
                write_parquet(&agents_pq, &agents_batch());
            }
            if !orders_pq.exists() {
                write_parquet(&orders_pq, &orders_batch());
            }
            if !metrics_pq.exists() {
                write_parquet(&metrics_pq, &metrics_batch());
            }
            if !empty_events_pq.exists() {
                write_parquet(&empty_events_pq, &empty_events_batch());
            }
            if !typed_data_pq.exists() {
                write_parquet(&typed_data_pq, &typed_data_batch());
            }
            if !events_delta.join("_delta_log").is_dir() {
                write_events_delta(&events_delta).await;
            }
            dir
        })
        .await
        .clone()
}

async fn engine_with_fixtures() -> LocalEngine {
    let dir = ensure_seeded_fixtures().await;
    let mut engine = LocalEngine::new();
    engine.register_table("events", dir.join("events.parquet"));
    engine.register_table("agents", dir.join("agents.parquet"));
    engine.register_table("orders", dir.join("orders.parquet"));
    engine.register_table("metrics", dir.join("metrics.parquet"));
    engine.register_table("empty_events", dir.join("empty_events.parquet"));
    engine.register_table("typed_data", dir.join("typed_data.parquet"));
    engine.register_table("events_delta", dir.join("events_delta"));
    engine
}

#[tokio::test]
async fn exec_core_pipes_parquet() {
    let engine = engine_with_fixtures().await;
    let sql = include_str!("../../../tests/fixtures/queries/core_pipes.sql");
    let res = engine.execute(sql).await.expect("execute core_pipes");
    assert_eq!(res.rows.len(), 3);
    assert_eq!(res.rows[0]["agent_id"], json!("a2"));
    assert_eq!(res.rows[0]["denials"], json!(3));
    assert_eq!(res.rows[1]["agent_id"], json!("a1"));
    assert_eq!(res.rows[1]["denials"], json!(2));
    assert_eq!(res.rows[2]["agent_id"], json!("a3"));
    assert_eq!(res.rows[2]["denials"], json!(1));
}

#[tokio::test]
async fn exec_delta_lake_table_and_cross_join_parquet() {
    let engine = engine_with_fixtures().await;
    let sql = "FROM events_delta
               |> AS d
               |> WHERE d.status = 'DENY'
               |> JOIN agents AS a ON d.agent_id = a.agent_id
               |> AGGREGATE COUNT(*) AS denials GROUP BY a.team
               |> ORDER BY denials DESC, team ASC";
    let res = engine.execute(sql).await.expect("execute delta join");
    assert_eq!(res.rows.len(), 3);
    assert_eq!(res.rows[0]["team"], json!("sec"));
    assert_eq!(res.rows[0]["denials"], json!(5));
}

#[tokio::test]
async fn exec_select_and_select_distinct() {
    let engine = engine_with_fixtures().await;
    let res = engine
        .execute("FROM events |> SELECT DISTINCT status |> ORDER BY status ASC")
        .await
        .expect("exec");
    assert_eq!(res.rows.len(), 2);
    assert_eq!(res.rows[0]["status"], json!("ALLOW"));
    assert_eq!(res.rows[1]["status"], json!("DENY"));
}

#[tokio::test]
async fn exec_extend_chaining_references_previous_extend() {
    let engine = engine_with_fixtures().await;
    let res = engine
        .execute(
            "FROM events
             |> WHERE event_id <= 2
             |> EXTEND latency_ms * 2 AS doubled
             |> EXTEND doubled + 10 AS final_ms
             |> SELECT event_id, doubled, final_ms
             |> ORDER BY event_id ASC",
        )
        .await
        .expect("exec");
    assert_eq!(res.rows.len(), 2);
    assert_eq!(res.rows[0]["doubled"], json!(240));
    assert_eq!(res.rows[0]["final_ms"], json!(250));
    assert_eq!(res.rows[1]["doubled"], json!(30));
    assert_eq!(res.rows[1]["final_ms"], json!(40));
}

#[tokio::test]
async fn exec_set_shadowing_preserves_schema_and_updates_values() {
    let engine = engine_with_fixtures().await;
    let res = engine
        .execute(
            "FROM events
             |> WHERE event_id = 1
             |> SET latency_ms = latency_ms + 5, status = LOWER(status)
             |> SET latency_ms = latency_ms * 2",
        )
        .await
        .expect("exec set");
    assert_eq!(res.rows.len(), 1);
    assert_eq!(res.rows[0]["latency_ms"], json!(250));
    assert_eq!(res.rows[0]["status"], json!("deny"));
    assert_eq!(res.schema.len(), 6);
    let names: Vec<&str> = res.schema.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "event_id",
            "agent_id",
            "status",
            "latency_ms",
            "region",
            "ts_epoch"
        ]
    );
}

#[tokio::test]
async fn exec_drop_removes_columns() {
    let engine = engine_with_fixtures().await;
    let res = engine
        .execute("FROM events |> DROP ts_epoch, region |> LIMIT 1")
        .await
        .expect("exec drop");
    let names: Vec<&str> = res.schema.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, vec!["event_id", "agent_id", "status", "latency_ms"]);
}

#[tokio::test]
async fn exec_rename_updates_column_names() {
    let engine = engine_with_fixtures().await;
    let res = engine
        .execute_with_dialect(
            "FROM events
             |> WHERE event_id = 1
             |> RENAME latency_ms AS lat_ms, status AS outcome
             |> SELECT event_id, lat_ms, outcome",
            pipesql_core::PipeDialect::GoogleSql,
        )
        .await
        .expect("exec rename");
    assert_eq!(res.rows.len(), 1);
    assert_eq!(res.rows[0]["lat_ms"], json!(120));
    assert_eq!(res.rows[0]["outcome"], json!("DENY"));
}

#[tokio::test]
async fn exec_as_alias_visible_in_where_and_join() {
    let engine = engine_with_fixtures().await;
    let res = engine
        .execute(
            "FROM events
             |> AS ev
             |> WHERE ev.status = 'DENY' AND ev.latency_ms >= 150
             |> JOIN agents AS ag ON ev.agent_id = ag.agent_id
             |> WHERE ag.active = true
             |> SELECT ev.event_id, ag.team, ev.latency_ms
             |> ORDER BY event_id ASC",
        )
        .await
        .expect("exec as join");
    assert_eq!(res.rows.len(), 2);
    assert_eq!(res.rows[0]["event_id"], json!(4));
    assert_eq!(res.rows[1]["event_id"], json!(11));
}

#[tokio::test]
async fn exec_left_join_with_subquery_rhs() {
    let engine = engine_with_fixtures().await;
    let res = engine
        .execute(
            "FROM agents
             |> AS a
             |> LEFT JOIN (FROM orders |> AGGREGATE SUM(amount) AS total_amt GROUP BY agent_id) AS o
                ON a.agent_id = o.agent_id
             |> WHERE a.active = true
             |> SELECT a.agent_id, COALESCE(o.total_amt, 0.0) AS spend
             |> ORDER BY agent_id ASC",
        )
        .await
        .expect("exec left join subquery");
    assert_eq!(res.rows.len(), 3);
    assert_eq!(res.rows[0]["agent_id"], json!("a1"));
    assert_eq!(res.rows[0]["spend"], json!(80.0));
    assert_eq!(res.rows[1]["agent_id"], json!("a2"));
    assert_eq!(res.rows[1]["spend"], json!(45.0));
    assert_eq!(res.rows[2]["agent_id"], json!("a4"));
    assert_eq!(res.rows[2]["spend"], json!(60.0));
}

#[tokio::test]
async fn exec_aggregate_ungrouped_and_grouped_column_order() {
    let engine = engine_with_fixtures().await;
    let ungrouped = engine
        .execute("FROM events |> AGGREGATE COUNT(*) AS cnt, MAX(latency_ms) AS max_lat")
        .await
        .expect("ungrouped");
    assert_eq!(ungrouped.rows[0]["cnt"], json!(12));
    assert_eq!(ungrouped.rows[0]["max_lat"], json!(200));

    let grouped = engine
        .execute("FROM orders |> AGGREGATE SUM(amount) AS total GROUP BY category |> ORDER BY total DESC")
        .await
        .expect("grouped");
    let cols: Vec<&str> = grouped.schema.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(cols, vec!["category", "total"]);
    assert_eq!(grouped.rows[0]["category"], json!("gpu"));
}

#[tokio::test]
async fn exec_order_by_limit_and_offset() {
    let engine = engine_with_fixtures().await;
    let res = engine
        .execute("FROM events |> ORDER BY latency_ms DESC |> LIMIT 3 OFFSET 2")
        .await
        .expect("limit offset");
    assert_eq!(res.rows.len(), 3);
    assert_eq!(res.rows[0]["latency_ms"], json!(120));
    assert_eq!(res.rows[1]["latency_ms"], json!(90));
    assert_eq!(res.rows[2]["latency_ms"], json!(80));
}

#[tokio::test]
async fn exec_distinct_operator() {
    let engine = engine_with_fixtures().await;
    let res = engine
        .execute_with_dialect(
            "FROM events |> SELECT region |> DISTINCT |> ORDER BY region ASC",
            pipesql_core::PipeDialect::GoogleSql,
        )
        .await
        .expect("distinct");
    assert_eq!(res.rows.len(), 4);
    assert_eq!(res.rows[0]["region"], json!("ap-south"));
}

#[tokio::test]
async fn exec_window_followed_by_where() {
    let engine = engine_with_fixtures().await;
    let res = engine
        .execute_with_dialect(
            "FROM events
             |> WINDOW ROW_NUMBER() OVER (PARTITION BY agent_id ORDER BY latency_ms DESC) AS rn
             |> WHERE rn = 1
             |> SELECT agent_id, event_id, latency_ms
             |> ORDER BY agent_id ASC",
            pipesql_core::PipeDialect::GoogleSql,
        )
        .await
        .expect("window");
    assert_eq!(res.rows.len(), 4);
    assert_eq!(res.rows[0]["latency_ms"], json!(120));
    assert_eq!(res.rows[1]["latency_ms"], json!(200));
    assert_eq!(res.rows[2]["latency_ms"], json!(90));
    assert_eq!(res.rows[3]["latency_ms"], json!(40));
}

#[tokio::test]
async fn exec_union_intersect_except() {
    let engine = engine_with_fixtures().await;
    let u = engine
        .execute("FROM events |> SELECT agent_id |> UNION ALL (FROM agents |> SELECT agent_id)")
        .await
        .expect("union all");
    assert_eq!(u.rows.len(), 16);

    let e = engine
        .execute(
            "FROM agents |> SELECT agent_id |> EXCEPT (FROM events |> WHERE status = 'ALLOW' |> SELECT agent_id) |> ORDER BY agent_id ASC",
        )
        .await
        .expect("except");
    assert_eq!(e.rows.len(), 1);
    assert_eq!(e.rows[0]["agent_id"], json!("a4"));

    let i = engine
        .execute(
            "FROM agents |> SELECT agent_id |> INTERSECT (FROM orders |> SELECT agent_id) |> ORDER BY agent_id ASC",
        )
        .await
        .expect("intersect");
    assert_eq!(i.rows.len(), 4);
}

#[tokio::test]
async fn exec_tablesample_rows_and_percent() {
    let engine = engine_with_fixtures().await;
    let rows_res = engine
        .execute("FROM events |> TABLESAMPLE (4 ROWS)")
        .await
        .expect("tablesample rows");
    assert_eq!(rows_res.rows.len(), 4);

    let pct_res = engine
        .execute("FROM events |> TABLESAMPLE SYSTEM (100 PERCENT)")
        .await
        .expect("tablesample 100 pct");
    assert_eq!(pct_res.rows.len(), 12);
}

#[tokio::test]
async fn exec_cte_and_nested_pipe_subquery_in_where() {
    let engine = engine_with_fixtures().await;
    let res = engine
        .execute(
            "WITH active_gold AS (
                FROM agents |> WHERE active = true AND tier = 'gold' |> SELECT agent_id
             )
             FROM events
             |> WHERE agent_id IN (FROM active_gold)
                AND EXISTS (FROM orders |> WHERE orders.agent_id = events.agent_id AND amount > 20)
             |> AGGREGATE COUNT(*) AS cnt",
        )
        .await
        .expect("cte + nested subquery");
    assert_eq!(res.rows[0]["cnt"], json!(4));
}

#[tokio::test]
async fn exec_standard_select_base_with_pipes() {
    let engine = engine_with_fixtures().await;
    let res = engine
        .execute(
            "SELECT agent_id, amount FROM orders WHERE amount >= 40
             |> AGGREGATE COUNT(*) AS big_orders GROUP BY agent_id
             |> ORDER BY agent_id ASC",
        )
        .await
        .expect("select base");
    assert_eq!(res.rows.len(), 3);
}

#[tokio::test]
async fn exec_backtick_identifiers_and_quoted_columns() {
    let engine = engine_with_fixtures().await;
    let res = engine
        .execute("FROM `events` |> WHERE `event_id` = 1 |> SELECT `event_id` AS `id_out`")
        .await
        .expect("backtick");
    assert_eq!(res.rows[0]["id_out"], json!(1));
}

#[tokio::test]
async fn exec_csv_and_ndjson_table_registration() {
    let tmp = TempDir::new().expect("tmp");
    let csv_path = tmp.path().join("items.csv");
    std::fs::write(&csv_path, "id,val\n1,10\n2,25\n").expect("write csv");

    let json_path = tmp.path().join("items.ndjson");
    std::fs::write(
        &json_path,
        "{\"id\":1,\"tag\":\"ok\"}\n{\"id\":2,\"tag\":\"vip\"}\n",
    )
    .expect("write json");

    let mut engine = LocalEngine::new();
    engine.register_table("csv_items", &csv_path);
    engine.register_table("json_items", &json_path);

    let res = engine
        .execute(
            "FROM csv_items AS c
             |> JOIN json_items AS j ON c.id = j.id
             |> WHERE c.val > 15
             |> SELECT c.id, j.tag",
        )
        .await
        .expect("csv+json");
    assert_eq!(res.rows.len(), 1);
    assert_eq!(res.rows[0]["tag"], json!("vip"));
}

#[tokio::test]
async fn exec_explain_returns_stages_and_plans() {
    let engine = engine_with_fixtures().await;
    let exp = engine
        .explain("FROM events |> WHERE status = 'DENY' |> LIMIT 2")
        .await
        .expect("explain");
    assert_eq!(exp.stage_count, 2);
    assert_eq!(exp.stages, vec!["WHERE", "LIMIT"]);
    assert!(exp.logical_plan.is_some());
    assert!(exp.physical_plan.is_some());
}

#[tokio::test]
async fn exec_output_formatters_table_json_csv() {
    let engine = engine_with_fixtures().await;
    let res = engine
        .execute("FROM agents |> WHERE agent_id = 'a1' |> SELECT agent_id, team")
        .await
        .expect("exec");
    let tbl = res.to_table_string();
    assert!(tbl.contains("agent_id"));
    assert!(tbl.contains("sec"));
    let js = res.to_json_string().expect("json");
    assert!(js.contains("\"agent_id\": \"a1\""));
    let csv = res.to_csv_string();
    assert_eq!(csv, "agent_id,team\na1,sec\n");
}

#[tokio::test]
async fn exec_differential_suite_passes_all_seeded_fixtures() {
    let _ = ensure_seeded_fixtures().await;
    let diff_dir = workspace_root().join("tests").join("differential");
    let report = pipesql_exec::diff::run_diff_suite_with_options(
        &diff_dir,
        &pipesql_exec::diff::DiffOptions {
            pipe_dialect: pipesql_core::PipeDialect::GoogleSql,
            strict_column_order: false,
            check_types: true,
            strict_types: false,
        },
    )
    .await
    .expect("diff suite");
    assert!(
        report.total >= 12,
        "expected >= 12 differential fixtures, found {}",
        report.total
    );
    for case in &report.cases {
        assert!(
            case.passed,
            "differential case `{}` failed: {:?}",
            case.name, case.message
        );
    }
    assert_eq!(report.failed, 0);
}

#[tokio::test]
async fn exec_prevalidate_100_query_databricks_corpus() {
    let engine = engine_with_fixtures().await;
    let corpus_dir = workspace_root()
        .join("tests")
        .join("differential")
        .join("corpus");

    let mut sql_files: Vec<PathBuf> = std::fs::read_dir(&corpus_dir)
        .expect("read corpus dir")
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .filter(|p| p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("sql"))
        .collect();
    sql_files.sort();
    assert_eq!(
        sql_files.len(),
        122,
        "expected exactly 122 corpus queries, found {}",
        sql_files.len()
    );

    for sql_path in &sql_files {
        let name = sql_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown");
        let sql = std::fs::read_to_string(sql_path).expect("read corpus sql");

        // 1. Parse + lossless idempotent formatting
        let formatted = pipesql_core::format_sql(&sql)
            .unwrap_or_else(|e| panic!("format failed on {name}: {e}"));
        let formatted_again = pipesql_core::format_sql(&formatted)
            .unwrap_or_else(|e| panic!("re-format failed on {name}: {e}"));
        assert_eq!(
            formatted, formatted_again,
            "non-idempotent format on {name}"
        );

        // 2. Compile cleanly for all 3 SQL lowering targets (using GoogleSql source dialect for full corpus)
        for dialect in [
            pipesql_core::Dialect::DataFusion,
            pipesql_core::Dialect::DuckDb,
            pipesql_core::Dialect::Ansi,
        ] {
            pipesql_core::compile(
                &sql,
                &pipesql_core::CompileOptions {
                    dialect,
                    source_dialect: pipesql_core::PipeDialect::GoogleSql,
                    pretty: true,
                },
            )
            .unwrap_or_else(|e| panic!("compile ({dialect:?}) failed on {name}: {e}"));
        }

        // 3. Execute in DataFusion over seeded Parquet fixtures
        let res = engine
            .execute_with_dialect(&sql, pipesql_core::PipeDialect::GoogleSql)
            .await
            .unwrap_or_else(|e| panic!("DataFusion execution failed on {name}: {e}"));
        assert!(
            !res.schema.is_empty(),
            "corpus query {name} produced empty schema"
        );
    }
}

#[tokio::test]
async fn exec_diff_supports_suite_meta_sql_dir_strict_columns_and_markdown() {
    let _ = ensure_seeded_fixtures().await;
    let tmp = TempDir::new().expect("tmp");
    let sql_dir = tmp.path().join("sqls");
    let out_dir = tmp.path().join("live");
    std::fs::create_dir_all(&sql_dir).expect("mkdir sqls");
    std::fs::create_dir_all(&out_dir).expect("mkdir live");

    std::fs::write(
        sql_dir.join("case1.sql"),
        "FROM agents |> WHERE active = true |> SELECT agent_id, team |> ORDER BY agent_id ASC\n",
    )
    .expect("write sql");
    std::fs::write(
        sql_dir.join("case2_err.sql"),
        "FROM missing_table |> SELECT a\n",
    )
    .expect("write err sql");

    let agents_abs = strip_windows_verbatim(
        std::fs::canonicalize(fixture_data_dir().join("agents.parquet"))
            .expect("canonicalize agents"),
    );
    std::fs::write(
        out_dir.join("suite.meta.json"),
        serde_json::to_string_pretty(&json!({
            "sql_dir": sql_dir,
            "tables": { "agents": agents_abs },
            "order_sensitive": true,
            "column_order_sensitive": true,
            "float_tolerance": 1e-6
        }))
        .expect("json"),
    )
    .expect("write suite.meta.json");

    std::fs::write(
        out_dir.join("case1.expected.json"),
        serde_json::to_string_pretty(&json!({
            "manifest": {
                "schema": {
                    "columns": [
                        { "name": "agent_id", "type_name": "STRING" },
                        { "name": "team", "type_name": "STRING" }
                    ]
                }
            },
            "result": {
                "data_array": [
                    ["a1", "sec"],
                    ["a2", "sec"],
                    ["a4", "ops"]
                ]
            }
        }))
        .expect("json"),
    )
    .expect("write case1");

    std::fs::write(
        out_dir.join("case2_err.expected.json"),
        r#"{ "expected_error": true }"#,
    )
    .expect("write case2");

    let report = pipesql_exec::diff::run_diff_suite_with_options(
        &out_dir,
        &pipesql_exec::diff::DiffOptions {
            pipe_dialect: pipesql_core::PipeDialect::Databricks,
            strict_column_order: true,
            check_types: true,
            strict_types: false,
        },
    )
    .await
    .expect("diff suite");
    assert_eq!(report.total, 2);
    assert_eq!(report.passed, 2);
    assert_eq!(report.failed, 0);
    let md = report.to_markdown();
    assert!(md.contains("2/2 passed (0 failed)"));
    assert!(md.contains("`case1`"));
}

#[tokio::test]
async fn exec_rewritten_googlesql_corpus_matches_databricks_results() {
    let mut engine = LocalEngine::new();
    let data = fixture_data_dir();
    engine.register_table("events", data.join("events.parquet"));
    engine.register_table("agents", data.join("agents.parquet"));
    engine.register_table("orders", data.join("orders.parquet"));
    engine.register_table("metrics", data.join("metrics.parquet"));
    engine.register_table("empty_events", data.join("empty_events.parquet"));
    engine.register_table("typed_data", data.join("typed_data.parquet"));

    let corpus_dir = workspace_root()
        .join("tests")
        .join("differential")
        .join("corpus");
    let target_prefixes = [
        "017_", "044_", "045_", "046_", "047_", "048_", "049_", "050_", "075_", "076_", "077_",
        "078_", "079_", "080_", "081_", "082_", "092_",
    ];

    let mut tested = 0usize;
    let mut entries: Vec<_> = std::fs::read_dir(&corpus_dir)
        .expect("read corpus")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("sql"))
        .collect();
    entries.sort();

    for path in entries {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .expect("utf8 filename");
        if !target_prefixes.iter().any(|p| name.starts_with(p)) {
            continue;
        }
        let sql = std::fs::read_to_string(&path).expect("read sql");
        assert!(
            pipesql_core::check(&sql, pipesql_core::PipeDialect::GoogleSql).is_ok(),
            "expected GoogleSql acceptance for {name}"
        );
        assert!(
            pipesql_core::check(&sql, pipesql_core::PipeDialect::Databricks).is_err(),
            "expected Databricks rejection for {name}"
        );

        let (rewritten, count) =
            pipesql_core::rewrite_sql(&sql, pipesql_core::PipeDialect::Databricks)
                .expect("rewrite_sql");
        assert!(count > 0, "expected rewrite count > 0 for {name}");
        assert!(
            pipesql_core::check(&rewritten, pipesql_core::PipeDialect::Databricks).is_ok(),
            "rewritten SQL failed Databricks check for {name}:\n{rewritten}"
        );

        let orig_res = engine
            .execute_with_dialect(&sql, pipesql_core::PipeDialect::GoogleSql)
            .await
            .unwrap_or_else(|e| panic!("original {name} failed: {e}"));
        let rew_res = engine
            .execute_with_dialect(&rewritten, pipesql_core::PipeDialect::Databricks)
            .await
            .unwrap_or_else(|e| panic!("rewritten {name} failed: {e}"));

        let orig_cols: Vec<_> = orig_res.schema.iter().map(|c| &c.name).collect();
        let rew_cols: Vec<_> = rew_res.schema.iter().map(|c| &c.name).collect();
        assert_eq!(orig_cols, rew_cols, "column order mismatch on {name}");
        assert_eq!(orig_res.rows, rew_res.rows, "row data mismatch on {name}");
        tested += 1;
    }
    assert_eq!(tested, 17);
}

#[tokio::test]
async fn exec_schema_aware_direct_pivot_without_preceding_select() {
    let mut engine = LocalEngine::new();
    engine.register_table("orders", fixture_data_dir().join("orders.parquet"));

    // Direct `FROM orders |> WHERE ... |> DROP ... |> PIVOT (...)` works without explicit `SELECT`.
    let sql = "FROM orders |> WHERE amount > 0 |> DROP order_id |> PIVOT (SUM(amount) FOR category IN ('compute', 'gpu')) |> ORDER BY agent_id";
    let res = engine.execute(sql).await.expect("execute direct pivot");
    let cols: Vec<&str> = res.schema.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(cols, vec!["agent_id", "compute", "gpu"]);
    assert!(!res.rows.is_empty());

    let explained = engine.explain(sql).await.expect("explain direct pivot");
    assert!(explained
        .compiled_sql
        .contains("SUM(CASE WHEN category = 'compute'"));
    assert!(explained.logical_plan.is_some());
}
