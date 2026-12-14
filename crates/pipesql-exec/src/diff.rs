//! Differential verification harness comparing local DataFusion execution against expected
//! JSON fixtures (including live Databricks SQL Statement Execution API JSON payloads).

use crate::{ExecError, LocalEngine};
use pipesql_core::PipeDialect;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Summary report across all `<case>.sql` + `<case>.expected.json` pairs in a directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffReport {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub cases: Vec<DiffCaseOutcome>,
}

impl DiffReport {
    /// Render a GitHub-flavored Markdown summary table for compatibility reporting.
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "## Differential Verification Report\n\n**Summary:** {}/{} passed ({} failed)\n\n",
            self.passed, self.total, self.failed
        ));
        out.push_str("| Case | Status | Details |\n|---|---|---|\n");
        for c in &self.cases {
            let status = if c.passed { "PASS" } else { "FAIL" };
            let details = c
                .message
                .as_deref()
                .unwrap_or("ok")
                .replace('\n', " ")
                .replace('|', "\\|");
            out.push_str(&format!("| `{}` | {} | {} |\n", c.name, status, details));
        }
        out
    }
}

/// Per-case comparison outcome.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffCaseOutcome {
    pub name: String,
    pub passed: bool,
    pub message: Option<String>,
}

/// Options controlling differential verification behavior.
#[derive(Debug, Clone)]
pub struct DiffOptions {
    pub pipe_dialect: PipeDialect,
    pub strict_column_order: bool,
    pub check_types: bool,
    pub strict_types: bool,
}

impl Default for DiffOptions {
    fn default() -> Self {
        Self {
            pipe_dialect: PipeDialect::Databricks,
            strict_column_order: false,
            check_types: true,
            strict_types: false,
        }
    }
}

#[derive(Debug, Deserialize)]
struct NativeExpected {
    #[serde(default)]
    tables: BTreeMap<String, String>,
    #[serde(default)]
    order_sensitive: Option<bool>,
    #[serde(default)]
    column_order_sensitive: Option<bool>,
    #[serde(default)]
    float_tolerance: Option<f64>,
    #[serde(default)]
    expected_error: bool,
    #[serde(default)]
    columns: Vec<String>,
    #[serde(default)]
    rows: Vec<Map<String, Value>>,
}

#[derive(Debug, Deserialize)]
struct DatabricksColumn {
    name: String,
    #[serde(default)]
    type_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DatabricksSchema {
    columns: Vec<DatabricksColumn>,
}

#[derive(Debug, Deserialize)]
struct DatabricksManifest {
    schema: DatabricksSchema,
}

#[derive(Debug, Deserialize)]
struct DatabricksResult {
    #[serde(default)]
    data_array: Vec<Vec<Value>>,
}

/// Supports either a raw Databricks SQL Statement Execution API response or one augmented with
/// `tables`, `order_sensitive`, `column_order_sensitive`, and `float_tolerance` metadata.
#[derive(Debug, Deserialize)]
struct DatabricksExpected {
    #[serde(default)]
    tables: BTreeMap<String, String>,
    #[serde(default)]
    order_sensitive: Option<bool>,
    #[serde(default)]
    column_order_sensitive: Option<bool>,
    #[serde(default)]
    float_tolerance: Option<f64>,
    manifest: DatabricksManifest,
    result: DatabricksResult,
}

#[derive(Debug, Deserialize, Default)]
struct SuiteMeta {
    #[serde(default)]
    sql_dir: Option<String>,
    #[serde(default)]
    tables: BTreeMap<String, String>,
    #[serde(default)]
    order_sensitive: Option<bool>,
    #[serde(default)]
    column_order_sensitive: Option<bool>,
    #[serde(default)]
    float_tolerance: Option<f64>,
}

#[derive(Debug, Deserialize, Default)]
struct SidecarMeta {
    #[serde(default)]
    tables: BTreeMap<String, String>,
    #[serde(default)]
    order_sensitive: Option<bool>,
    #[serde(default)]
    column_order_sensitive: Option<bool>,
    #[serde(default)]
    float_tolerance: Option<f64>,
}

struct NormalizedFixture {
    tables: BTreeMap<String, String>,
    order_sensitive: bool,
    column_order_sensitive: bool,
    float_tolerance: f64,
    expected_error: bool,
    columns: Vec<String>,
    column_types: Vec<(String, String)>,
    rows: Vec<BTreeMap<String, Value>>,
}

/// Run all differential `<case>.sql` / `<case>.expected.json` fixtures in `fixtures_dir`.
pub async fn run_diff_suite(fixtures_dir: &Path) -> Result<DiffReport, ExecError> {
    run_diff_suite_with_options(fixtures_dir, &DiffOptions::default()).await
}

/// Run differential fixtures with configurable [`DiffOptions`].
pub async fn run_diff_suite_with_options(
    fixtures_dir: &Path,
    opts: &DiffOptions,
) -> Result<DiffReport, ExecError> {
    if !fixtures_dir.exists() {
        return Err(ExecError::InvalidTablePath(format!(
            "fixtures directory does not exist: {}",
            fixtures_dir.display()
        )));
    }

    let suite_meta_path = fixtures_dir.join("suite.meta.json");
    let suite_meta = if suite_meta_path.exists() {
        let raw = std::fs::read_to_string(&suite_meta_path)?;
        serde_json::from_str::<SuiteMeta>(&raw)?
    } else {
        SuiteMeta::default()
    };

    let mut pairs: Vec<(String, PathBuf, PathBuf)> = Vec::new();
    let mut pre_failures: Vec<DiffCaseOutcome> = Vec::new();

    if let Some(sql_dir_rel) = &suite_meta.sql_dir {
        let sql_dir = resolve_fixture_path(fixtures_dir, sql_dir_rel);
        let mut expected_files: Vec<PathBuf> = Vec::new();
        for entry in std::fs::read_dir(fixtures_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file()
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(".expected.json"))
            {
                expected_files.push(path);
            }
        }
        expected_files.sort();

        for expected_path in expected_files {
            let file_name = expected_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            let stem = file_name
                .strip_suffix(".expected.json")
                .unwrap_or("unknown")
                .to_string();
            let sql_path = sql_dir.join(format!("{stem}.sql"));
            if !sql_path.exists() {
                pre_failures.push(DiffCaseOutcome {
                    name: stem,
                    passed: false,
                    message: Some(format!("missing SQL file: {}", sql_path.display())),
                });
                continue;
            }
            pairs.push((stem, sql_path, expected_path));
        }
    } else {
        let mut sql_files: Vec<PathBuf> = Vec::new();
        for entry in std::fs::read_dir(fixtures_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("sql") {
                sql_files.push(path);
            }
        }
        sql_files.sort();

        for sql_path in sql_files {
            let stem = sql_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("unknown")
                .to_string();
            let expected_path = fixtures_dir.join(format!("{stem}.expected.json"));
            if !expected_path.exists() {
                pre_failures.push(DiffCaseOutcome {
                    name: stem,
                    passed: false,
                    message: Some(format!(
                        "missing expected file: {}",
                        expected_path.display()
                    )),
                });
                continue;
            }
            pairs.push((stem, sql_path, expected_path));
        }
    }

    let mut cases = Vec::with_capacity(pre_failures.len() + pairs.len());
    let mut passed = 0usize;
    let mut failed = pre_failures.len();
    cases.extend(pre_failures);

    for (stem, sql_path, expected_path) in pairs {
        let outcome = run_single_case(
            fixtures_dir,
            &suite_meta,
            opts,
            &stem,
            &sql_path,
            &expected_path,
        )
        .await;
        if outcome.passed {
            passed += 1;
        } else {
            failed += 1;
        }
        cases.push(outcome);
    }

    Ok(DiffReport {
        total: cases.len(),
        passed,
        failed,
        cases,
    })
}

async fn run_single_case(
    fixtures_dir: &Path,
    suite_meta: &SuiteMeta,
    opts: &DiffOptions,
    name: &str,
    sql_path: &Path,
    expected_path: &Path,
) -> DiffCaseOutcome {
    match run_single_case_inner(fixtures_dir, suite_meta, opts, sql_path, expected_path).await {
        Ok(None) => DiffCaseOutcome {
            name: name.to_string(),
            passed: true,
            message: None,
        },
        Ok(Some(mismatch)) => DiffCaseOutcome {
            name: name.to_string(),
            passed: false,
            message: Some(mismatch),
        },
        Err(err) => DiffCaseOutcome {
            name: name.to_string(),
            passed: false,
            message: Some(err.to_string()),
        },
    }
}

async fn run_single_case_inner(
    fixtures_dir: &Path,
    suite_meta: &SuiteMeta,
    opts: &DiffOptions,
    sql_path: &Path,
    expected_path: &Path,
) -> Result<Option<String>, ExecError> {
    let sql = std::fs::read_to_string(sql_path)?;
    let expected_raw = std::fs::read_to_string(expected_path)?;
    let stem = sql_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();

    let local_sidecar = fixtures_dir.join(format!("{stem}.meta.json"));
    let sql_dir_sidecar = sql_path
        .parent()
        .unwrap_or(fixtures_dir)
        .join(format!("{stem}.meta.json"));
    let sidecar_path = if local_sidecar.exists() {
        local_sidecar
    } else {
        sql_dir_sidecar
    };

    let fixture = parse_expected_fixture(&expected_raw, &sidecar_path, suite_meta)?;

    let mut engine = LocalEngine::new();
    for (table_name, rel_path) in &fixture.tables {
        let resolved = resolve_fixture_path(fixtures_dir, rel_path);
        engine.register_table(table_name.clone(), resolved);
    }

    let exec_res = engine.execute_with_dialect(&sql, opts.pipe_dialect).await;
    if fixture.expected_error {
        return match exec_res {
            Err(_) => Ok(None),
            Ok(res) => Ok(Some(format!(
                "expected query error, but DataFusion succeeded with {} row(s)",
                res.rows.len()
            ))),
        };
    }

    let actual = exec_res?;

    if !fixture.columns.is_empty() {
        let mut exp_cols: Vec<String> = fixture
            .columns
            .iter()
            .map(|c| c.to_ascii_lowercase())
            .collect();
        let mut act_cols: Vec<String> = actual
            .schema
            .iter()
            .map(|c| c.name.to_ascii_lowercase())
            .collect();

        let strict_order = fixture.column_order_sensitive || opts.strict_column_order;
        if !strict_order {
            exp_cols.sort();
            act_cols.sort();
        }
        if exp_cols != act_cols {
            return Ok(Some(format!(
                "column mismatch: expected {:?}, got {:?}",
                exp_cols, act_cols
            )));
        }
    }

    if opts.check_types && !fixture.column_types.is_empty() {
        let actual_types: BTreeMap<String, &str> = actual
            .schema
            .iter()
            .map(|c| (c.name.to_ascii_lowercase(), c.data_type.as_str()))
            .collect();
        for (col_name, exp_type) in &fixture.column_types {
            if let Some(act_type) = actual_types.get(&col_name.to_ascii_lowercase()) {
                if !types_compatible(exp_type, act_type, opts.strict_types) {
                    return Ok(Some(format!(
                        "type mismatch on column `{col_name}`: expected Databricks `{exp_type}`, got Arrow `{act_type}`"
                    )));
                }
            }
        }
    }

    let mut act_rows: Vec<BTreeMap<String, Value>> =
        actual.rows.iter().map(normalize_row_map).collect();
    let mut exp_rows: Vec<BTreeMap<String, Value>> = fixture.rows;

    if !fixture.order_sensitive {
        act_rows.sort_by_key(canonical_sort_key);
        exp_rows.sort_by_key(canonical_sort_key);
    }

    if act_rows.len() != exp_rows.len() {
        return Ok(Some(format!(
            "row count mismatch: expected {}, got {}",
            exp_rows.len(),
            act_rows.len()
        )));
    }

    for (idx, (exp_row, act_row)) in exp_rows.iter().zip(act_rows.iter()).enumerate() {
        if let Some(diff_msg) = compare_rows(idx, exp_row, act_row, fixture.float_tolerance) {
            return Ok(Some(diff_msg));
        }
    }

    Ok(None)
}

fn resolve_fixture_path(fixtures_dir: &Path, rel_path: &str) -> PathBuf {
    let p = Path::new(rel_path);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        let joined = fixtures_dir.join(p);
        if joined.exists() {
            joined
        } else {
            PathBuf::from(rel_path)
        }
    }
}

fn parse_expected_fixture(
    expected_raw: &str,
    sidecar_path: &Path,
    suite_meta: &SuiteMeta,
) -> Result<NormalizedFixture, ExecError> {
    let root: Value = serde_json::from_str(expected_raw)?;
    let sidecar = if sidecar_path.exists() {
        serde_json::from_str::<SidecarMeta>(&std::fs::read_to_string(sidecar_path)?)?
    } else {
        SidecarMeta::default()
    };

    if root.get("manifest").is_some() && root.get("result").is_some() {
        let dbx: DatabricksExpected = serde_json::from_value(root)?;
        let tables = merge_tables(&suite_meta.tables, &sidecar.tables, &dbx.tables);
        let order_sensitive = dbx
            .order_sensitive
            .or(sidecar.order_sensitive)
            .or(suite_meta.order_sensitive)
            .unwrap_or(true);
        let column_order_sensitive = dbx
            .column_order_sensitive
            .or(sidecar.column_order_sensitive)
            .or(suite_meta.column_order_sensitive)
            .unwrap_or(false);
        let float_tolerance = dbx
            .float_tolerance
            .or(sidecar.float_tolerance)
            .or(suite_meta.float_tolerance)
            .unwrap_or(1e-6);

        let columns: Vec<String> = dbx
            .manifest
            .schema
            .columns
            .iter()
            .map(|c| c.name.clone())
            .collect();
        let column_types: Vec<(String, String)> = dbx
            .manifest
            .schema
            .columns
            .iter()
            .filter_map(|c| c.type_name.as_ref().map(|t| (c.name.clone(), t.clone())))
            .collect();
        let mut rows = Vec::with_capacity(dbx.result.data_array.len());
        for raw_row in &dbx.result.data_array {
            let mut map = BTreeMap::new();
            for (idx, col) in dbx.manifest.schema.columns.iter().enumerate() {
                let raw_val = raw_row.get(idx).cloned().unwrap_or(Value::Null);
                let parsed = parse_databricks_cell(raw_val, col.type_name.as_deref());
                map.insert(col.name.to_ascii_lowercase(), parsed);
            }
            rows.push(map);
        }
        Ok(NormalizedFixture {
            tables,
            order_sensitive,
            column_order_sensitive,
            float_tolerance,
            expected_error: false,
            columns,
            column_types,
            rows,
        })
    } else {
        let native: NativeExpected = serde_json::from_value(root)?;
        let tables = merge_tables(&suite_meta.tables, &sidecar.tables, &native.tables);
        let order_sensitive = native
            .order_sensitive
            .or(sidecar.order_sensitive)
            .or(suite_meta.order_sensitive)
            .unwrap_or(true);
        let column_order_sensitive = native
            .column_order_sensitive
            .or(sidecar.column_order_sensitive)
            .or(suite_meta.column_order_sensitive)
            .unwrap_or(false);
        let float_tolerance = native
            .float_tolerance
            .or(sidecar.float_tolerance)
            .or(suite_meta.float_tolerance)
            .unwrap_or(1e-6);

        let rows = native.rows.iter().map(normalize_row_map).collect();
        Ok(NormalizedFixture {
            tables,
            order_sensitive,
            column_order_sensitive,
            float_tolerance,
            expected_error: native.expected_error,
            columns: native.columns,
            column_types: Vec::new(),
            rows,
        })
    }
}

fn merge_tables(
    suite: &BTreeMap<String, String>,
    sidecar: &BTreeMap<String, String>,
    case: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut merged = suite.clone();
    for (k, v) in sidecar {
        merged.insert(k.clone(), v.clone());
    }
    for (k, v) in case {
        merged.insert(k.clone(), v.clone());
    }
    merged
}

fn parse_databricks_cell(val: Value, type_hint: Option<&str>) -> Value {
    match val {
        Value::Null => Value::Null,
        Value::String(s) => {
            if s.eq_ignore_ascii_case("null") {
                return Value::Null;
            }
            let upper = type_hint.map(|t| t.to_ascii_uppercase());
            match upper.as_deref() {
                Some("BOOLEAN") => match s.to_ascii_lowercase().as_str() {
                    "true" => Value::Bool(true),
                    "false" => Value::Bool(false),
                    _ => Value::String(s),
                },
                Some(
                    "BYTE" | "TINYINT" | "SHORT" | "SMALLINT" | "INT" | "INTEGER" | "LONG"
                    | "BIGINT",
                ) => s
                    .parse::<i64>()
                    .map(|n| Value::Number(n.into()))
                    .unwrap_or(Value::String(s)),
                Some(t) if t == "FLOAT" || t == "DOUBLE" || t.starts_with("DECIMAL") => s
                    .parse::<f64>()
                    .ok()
                    .and_then(serde_json::Number::from_f64)
                    .map(Value::Number)
                    .unwrap_or(Value::String(s)),
                Some(t) if t.starts_with("TIMESTAMP") => Value::String(normalize_timestamp_str(&s)),
                _ => Value::String(s),
            }
        }
        other => normalize_value(other),
    }
}

/// Normalize ISO-8601 UTC timestamp strings so `.000Z` and `Z` compare cleanly.
fn normalize_timestamp_str(s: &str) -> String {
    if let Some(prefix) = s.strip_suffix(".000Z") {
        format!("{prefix}Z")
    } else if let Some(prefix) = s.strip_suffix(".000000Z") {
        format!("{prefix}Z")
    } else {
        s.to_string()
    }
}

fn normalize_row_map(row: &Map<String, Value>) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    for (k, v) in row {
        out.insert(k.to_ascii_lowercase(), normalize_value(v.clone()));
    }
    out
}

fn normalize_value(val: Value) -> Value {
    match val {
        Value::String(ref s) if s.eq_ignore_ascii_case("null") => Value::Null,
        other => other,
    }
}

fn canonical_sort_key(row: &BTreeMap<String, Value>) -> String {
    let mut parts = Vec::with_capacity(row.len());
    for (k, v) in row {
        let vs = match v {
            Value::Null => "NULL".to_string(),
            Value::Number(n) => {
                if let Some(f) = n.as_f64() {
                    format!("{f:.6}")
                } else {
                    n.to_string()
                }
            }
            other => other.to_string(),
        };
        parts.push(format!("{k}={vs}"));
    }
    parts.join("|")
}

fn compare_rows(
    row_idx: usize,
    expected: &BTreeMap<String, Value>,
    actual: &BTreeMap<String, Value>,
    tolerance: f64,
) -> Option<String> {
    if expected.len() != actual.len() {
        return Some(format!(
            "row {row_idx} column count mismatch: expected {:?}, got {:?}",
            expected.keys().collect::<Vec<_>>(),
            actual.keys().collect::<Vec<_>>()
        ));
    }
    for (col, exp_val) in expected {
        let Some(act_val) = actual.get(col) else {
            return Some(format!("row {row_idx} missing column `{col}`"));
        };
        if !values_equal(exp_val, act_val, tolerance) {
            return Some(format!(
                "row {row_idx} column `{col}` mismatch: expected {exp_val}, got {act_val}"
            ));
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TypeFamily {
    Integer,
    FractionalNumeric,
    Boolean,
    String,
    Date,
    Timestamp,
    Other,
}

fn databricks_type_family(dbx_type: &str) -> TypeFamily {
    let upper = dbx_type.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "BYTE" | "TINYINT" | "SHORT" | "SMALLINT" | "INT" | "INTEGER" | "LONG" | "BIGINT"
    ) {
        TypeFamily::Integer
    } else if upper == "FLOAT" || upper == "DOUBLE" || upper.starts_with("DECIMAL") {
        TypeFamily::FractionalNumeric
    } else if upper == "BOOLEAN" {
        TypeFamily::Boolean
    } else if upper == "STRING" || upper == "CHAR" || upper == "VARCHAR" {
        TypeFamily::String
    } else if upper == "DATE" {
        TypeFamily::Date
    } else if upper.starts_with("TIMESTAMP") {
        TypeFamily::Timestamp
    } else {
        TypeFamily::Other
    }
}

fn arrow_type_family(arrow_type: &str) -> TypeFamily {
    let upper = arrow_type.to_ascii_uppercase();
    if upper.starts_with("INT") || upper.starts_with("UINT") {
        TypeFamily::Integer
    } else if upper.starts_with("FLOAT") || upper.starts_with("DECIMAL") {
        TypeFamily::FractionalNumeric
    } else if upper == "BOOLEAN" {
        TypeFamily::Boolean
    } else if upper.contains("UTF8") || upper.contains("STRING") {
        TypeFamily::String
    } else if upper.starts_with("DATE") {
        TypeFamily::Date
    } else if upper.starts_with("TIMESTAMP") {
        TypeFamily::Timestamp
    } else {
        TypeFamily::Other
    }
}

fn types_compatible(dbx_type: &str, arrow_type: &str, strict: bool) -> bool {
    let df = databricks_type_family(dbx_type);
    let af = arrow_type_family(arrow_type);
    if df == TypeFamily::Other || af == TypeFamily::Other {
        return true;
    }
    if strict {
        return df == af;
    }
    // In SQL literals like `latency_ms / 1000.0`, DataFusion may infer Float64 whereas Databricks produces DECIMAL.
    // Both map to `FractionalNumeric`. Also allow Int/Decimal128 widening when non-strict.
    df == af
}

fn values_equal(expected: &Value, actual: &Value, tolerance: f64) -> bool {
    match (expected, actual) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::Number(a), Value::Number(b)) => {
            if a == b {
                return true;
            }
            match (a.as_f64(), b.as_f64()) {
                (Some(fa), Some(fb)) => (fa - fb).abs() <= tolerance,
                _ => false,
            }
        }
        (Value::String(a), Value::String(b)) => {
            a == b || normalize_timestamp_str(a) == normalize_timestamp_str(b)
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len()
                && a.iter()
                    .zip(b.iter())
                    .all(|(x, y)| values_equal(x, y, tolerance))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(k, v)| b.get(k).is_some_and(|bv| values_equal(v, bv, tolerance)))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoder_never_panics_on_malformed_json_or_types() {
        let malformed_inputs = [
            "",
            "{}",
            "null",
            "[]",
            r#"{"manifest":{"schema":{"columns":[]}},"result":{"data_array":[["bad_int"]]}}"#,
            r#"{"manifest":{"schema":{"columns":[{"name":"x","type_name":"DECIMAL(10,2)"}]}},"result":{"data_array":[["not-a-number"],[null],["NULL"]]}}"#,
            r#"{"expected_error":true,"error_class":"PARSE_SYNTAX_ERROR"}"#,
        ];
        for raw in malformed_inputs {
            let _ = parse_expected_fixture(raw, Path::new("/nonexistent"), &SuiteMeta::default());
        }
        for hint in [
            None,
            Some("INT"),
            Some("DECIMAL(18,4)"),
            Some("BOOLEAN"),
            Some("TIMESTAMP"),
            Some("UNKNOWN"),
        ] {
            for val in [
                Value::Null,
                Value::Bool(true),
                Value::String("null".into()),
                Value::String("abc".into()),
                Value::String("2026-01-01T00:00:00.000Z".into()),
            ] {
                let _ = parse_databricks_cell(val, hint);
            }
        }
    }
}
