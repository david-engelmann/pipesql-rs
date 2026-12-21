//! Embedded Apache DataFusion execution engine and Delta Lake loader for Pipe SQL queries.
//!
//! ```no_run
//! # async fn demo() -> Result<(), pipesql_exec::ExecError> {
//! let mut engine = pipesql_exec::LocalEngine::new();
//! engine.register_table("events", "tests/fixtures/data/events.parquet");
//! let res = engine.execute("FROM events |> WHERE status = 'DENY' |> LIMIT 5").await?;
//! println!("{}", res.to_table_string());
//! # Ok(())
//! # }
//! ```

pub mod diff;

use datafusion::arrow::array::{
    Array, ArrayRef, BooleanArray, Date32Array, Date64Array, Decimal128Array, Float32Array,
    Float64Array, Int16Array, Int32Array, Int64Array, Int8Array, LargeStringArray, StringArray,
    StringViewArray, TimestampMicrosecondArray, TimestampMillisecondArray,
    TimestampNanosecondArray, TimestampSecondArray, UInt16Array, UInt32Array, UInt64Array,
    UInt8Array,
};
use datafusion::arrow::datatypes::DataType;
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::arrow::util::display::array_value_to_string;
use datafusion::prelude::{CsvReadOptions, JsonReadOptions, ParquetReadOptions, SessionContext};
use miette::Diagnostic;
use pipesql_core::{compile_with_schemas, parse, CompileOptions, Dialect, PipeDialect};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use thiserror::Error;
use url::Url;

/// Errors returned by [`LocalEngine`] and [`diff`].
#[derive(Debug, Error, Diagnostic)]
pub enum ExecError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Compile(#[from] pipesql_core::CompileError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Parse(#[from] pipesql_core::ParseError),

    #[error("I/O error: {0}")]
    #[diagnostic(code(pipesql::exec::io))]
    Io(#[from] std::io::Error),

    #[error("DataFusion error: {0}")]
    #[diagnostic(code(pipesql::exec::datafusion))]
    DataFusion(String),

    #[error("Delta Lake error: {0}")]
    #[diagnostic(code(pipesql::exec::delta))]
    Delta(String),

    #[error("invalid table path `{0}`")]
    #[diagnostic(code(pipesql::exec::invalid_table_path))]
    InvalidTablePath(String),

    #[error("JSON error: {0}")]
    #[diagnostic(code(pipesql::exec::json))]
    Serialization(#[from] serde_json::Error),

    #[error("execution error: {0}")]
    #[diagnostic(code(pipesql::exec::runtime))]
    Runtime(String),
}

/// Column name and Arrow data type string for an executed query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnSchema {
    pub name: String,
    pub data_type: String,
}

/// Materialized execution result from [`LocalEngine::execute`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueryResult {
    pub compiled_sql: String,
    pub schema: Vec<ColumnSchema>,
    pub rows: Vec<Map<String, Value>>,
}

impl QueryResult {
    /// Render rows as a deterministic ASCII table.
    pub fn to_table_string(&self) -> String {
        if self.schema.is_empty() {
            return "(empty schema)\n".to_string();
        }
        let headers: Vec<String> = self.schema.iter().map(|c| c.name.clone()).collect();
        let mut widths: Vec<usize> = headers.iter().map(|h| h.len()).collect();
        let mut grid: Vec<Vec<String>> = Vec::with_capacity(self.rows.len());

        for row in &self.rows {
            let mut cells = Vec::with_capacity(headers.len());
            for (idx, col) in headers.iter().enumerate() {
                let s = format_cell_value(row.get(col).unwrap_or(&Value::Null));
                if s.len() > widths[idx] {
                    widths[idx] = s.len();
                }
                cells.push(s);
            }
            grid.push(cells);
        }

        let border = format!(
            "+{}+\n",
            widths
                .iter()
                .map(|w| "-".repeat(*w + 2))
                .collect::<Vec<_>>()
                .join("+")
        );

        let mut out = String::new();
        out.push_str(&border);
        out.push('|');
        for (idx, h) in headers.iter().enumerate() {
            out.push_str(&format!(" {:width$} |", h, width = widths[idx]));
        }
        out.push('\n');
        out.push_str(&border);

        for row_cells in &grid {
            out.push('|');
            for (idx, cell) in row_cells.iter().enumerate() {
                out.push_str(&format!(" {:width$} |", cell, width = widths[idx]));
            }
            out.push('\n');
        }
        out.push_str(&border);
        out.push_str(&format!(
            "({} row{})\n",
            self.rows.len(),
            if self.rows.len() == 1 { "" } else { "s" }
        ));
        out
    }

    /// Render rows as pretty-printed JSON.
    pub fn to_json_string(&self) -> Result<String, ExecError> {
        Ok(serde_json::to_string_pretty(&self.rows)?)
    }

    /// Render rows as RFC-4180 CSV.
    pub fn to_csv_string(&self) -> String {
        let mut out = String::new();
        let headers: Vec<String> = self.schema.iter().map(|c| c.name.clone()).collect();
        out.push_str(
            &headers
                .iter()
                .map(|h| csv_escape(h))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
        for row in &self.rows {
            let line = headers
                .iter()
                .map(|col| {
                    let val = row.get(col).unwrap_or(&Value::Null);
                    if val.is_null() {
                        String::new()
                    } else {
                        csv_escape(&format_cell_value(val))
                    }
                })
                .collect::<Vec<_>>()
                .join(",");
            out.push_str(&line);
            out.push('\n');
        }
        out
    }
}

/// Explanation output from [`LocalEngine::explain`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainResult {
    pub compiled_sql: String,
    pub stage_count: usize,
    pub stages: Vec<String>,
    pub logical_plan: Option<String>,
    pub physical_plan: Option<String>,
}

/// Local DataFusion + Delta Lake execution engine.
#[derive(Debug, Default)]
pub struct LocalEngine {
    pub tables: BTreeMap<String, PathBuf>,
}

impl LocalEngine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a local Parquet, CSV, JSON, or Delta Lake directory under `name`.
    pub fn register_table(&mut self, name: impl Into<String>, path: impl Into<PathBuf>) {
        self.tables.insert(name.into(), path.into());
    }

    async fn build_context(&self) -> Result<SessionContext, ExecError> {
        let ctx = SessionContext::new();
        for (name, path) in &self.tables {
            register_path(&ctx, name, path).await?;
        }
        Ok(ctx)
    }

    async fn collect_registered_schemas(
        &self,
        ctx: &SessionContext,
    ) -> BTreeMap<String, Vec<String>> {
        let mut schemas = BTreeMap::new();
        for name in self.tables.keys() {
            if let Ok(provider) = ctx.table_provider(name.as_str()).await {
                let cols: Vec<String> = provider
                    .schema()
                    .fields()
                    .iter()
                    .map(|f| f.name().clone())
                    .collect();
                schemas.insert(name.to_ascii_lowercase(), cols);
            }
        }
        schemas
    }

    /// Compile and execute a Pipe SQL query against registered local tables (defaults to `Databricks`).
    pub async fn execute(&self, pipe_sql: &str) -> Result<QueryResult, ExecError> {
        self.execute_with_dialect(pipe_sql, PipeDialect::Databricks)
            .await
    }

    /// Compile and execute a Pipe SQL query using an explicit [`PipeDialect`].
    pub async fn execute_with_dialect(
        &self,
        pipe_sql: &str,
        source_dialect: PipeDialect,
    ) -> Result<QueryResult, ExecError> {
        let ctx = self.build_context().await?;
        let schemas = self.collect_registered_schemas(&ctx).await;
        let compiled_sql = compile_with_schemas(
            pipe_sql,
            &CompileOptions {
                dialect: Dialect::DataFusion,
                source_dialect,
                pretty: true,
            },
            &schemas,
        )?;
        let df = ctx
            .sql(&compiled_sql)
            .await
            .map_err(|e| ExecError::DataFusion(e.to_string()))?;

        let arrow_schema = df.schema().as_arrow().clone();
        let schema: Vec<ColumnSchema> = arrow_schema
            .fields()
            .iter()
            .map(|f| ColumnSchema {
                name: f.name().clone(),
                data_type: format!("{:?}", f.data_type()),
            })
            .collect();

        let batches = df
            .collect()
            .await
            .map_err(|e| ExecError::DataFusion(e.to_string()))?;

        let mut rows = Vec::new();
        for batch in &batches {
            rows.extend(batch_to_json_rows(batch)?);
        }

        Ok(QueryResult {
            compiled_sql,
            schema,
            rows,
        })
    }

    /// Compile a Pipe SQL query and inspect DataFusion logical/physical plans when tables are registered.
    pub async fn explain(&self, pipe_sql: &str) -> Result<ExplainResult, ExecError> {
        self.explain_with_dialect(pipe_sql, PipeDialect::Databricks)
            .await
    }

    /// Compile and explain a Pipe SQL query using an explicit [`PipeDialect`].
    pub async fn explain_with_dialect(
        &self,
        pipe_sql: &str,
        source_dialect: PipeDialect,
    ) -> Result<ExplainResult, ExecError> {
        let ast = parse(pipe_sql)?;
        pipesql_core::validate(&ast, pipe_sql, source_dialect)?;
        let stages: Vec<String> = ast.stages.iter().map(|s| s.op.name().to_string()).collect();

        let (ctx_opt, schemas) = if self.tables.is_empty() {
            (None, BTreeMap::new())
        } else {
            let ctx = self.build_context().await?;
            let schemas = self.collect_registered_schemas(&ctx).await;
            (Some(ctx), schemas)
        };

        let compiled_sql = pipesql_core::lower::lower_query_with_schemas(
            &ast,
            &CompileOptions {
                dialect: Dialect::DataFusion,
                source_dialect,
                pretty: true,
            },
            &schemas,
        )?;

        let (logical_plan, physical_plan) = if let Some(ctx) = ctx_opt {
            let df = ctx
                .sql(&compiled_sql)
                .await
                .map_err(|e| ExecError::DataFusion(e.to_string()))?;
            let logical = df.logical_plan().display_indent().to_string();
            let physical = df
                .create_physical_plan()
                .await
                .map(|p| {
                    datafusion::physical_plan::displayable(p.as_ref())
                        .indent(true)
                        .to_string()
                })
                .ok();
            (Some(logical), physical)
        } else {
            (None, None)
        };

        Ok(ExplainResult {
            compiled_sql,
            stage_count: ast.stages.len(),
            stages,
            logical_plan,
            physical_plan,
        })
    }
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

async fn register_path(ctx: &SessionContext, name: &str, path: &Path) -> Result<(), ExecError> {
    if !path.exists() {
        return Err(ExecError::InvalidTablePath(format!(
            "table `{name}` path does not exist: {}",
            path.display()
        )));
    }

    if path.is_dir() && path.join("_delta_log").is_dir() {
        let abs = strip_windows_verbatim(std::fs::canonicalize(path)?);
        let url = Url::from_directory_path(&abs).map_err(|()| {
            ExecError::InvalidTablePath(format!(
                "cannot convert Delta directory to file URL: {}",
                abs.display()
            ))
        })?;
        let table = deltalake::open_table(url)
            .await
            .map_err(|e| ExecError::Delta(e.to_string()))?;
        let provider = table
            .table_provider()
            .await
            .map_err(|e| ExecError::Delta(e.to_string()))?;
        ctx.register_table(name, provider)
            .map_err(|e| ExecError::DataFusion(e.to_string()))?;
        return Ok(());
    }

    let clean_path = strip_windows_verbatim(path.to_path_buf());
    let path_str = clean_path
        .to_str()
        .ok_or_else(|| ExecError::InvalidTablePath(format!("non-UTF8 path: {}", path.display())))?;

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());

    match ext.as_deref() {
        Some("csv") => {
            ctx.register_csv(name, path_str, CsvReadOptions::default())
                .await
                .map_err(|e| ExecError::DataFusion(e.to_string()))?;
        }
        Some("json" | "ndjson" | "jsonl") => {
            let opts = if ext.as_deref() == Some("json") {
                JsonReadOptions::default()
            } else {
                JsonReadOptions::default().file_extension(ext.as_deref().unwrap_or("json"))
            };
            ctx.register_json(name, path_str, opts)
                .await
                .map_err(|e| ExecError::DataFusion(e.to_string()))?;
        }
        _ => {
            ctx.register_parquet(name, path_str, ParquetReadOptions::default())
                .await
                .map_err(|e| ExecError::DataFusion(e.to_string()))?;
        }
    }
    Ok(())
}

fn batch_to_json_rows(batch: &RecordBatch) -> Result<Vec<Map<String, Value>>, ExecError> {
    let schema = batch.schema();
    let num_rows = batch.num_rows();
    let mut out = Vec::with_capacity(num_rows);

    for row_idx in 0..num_rows {
        let mut map = Map::with_capacity(batch.num_columns());
        for (col_idx, field) in schema.fields().iter().enumerate() {
            let col = batch.column(col_idx);
            let val = array_value_to_json(col, row_idx)?;
            map.insert(field.name().clone(), val);
        }
        out.push(map);
    }

    Ok(out)
}

fn array_value_to_json(array: &ArrayRef, row: usize) -> Result<Value, ExecError> {
    if array.is_null(row) {
        return Ok(Value::Null);
    }
    match array.data_type() {
        DataType::Null => Ok(Value::Null),
        DataType::Boolean => {
            let arr = array
                .as_any()
                .downcast_ref::<BooleanArray>()
                .ok_or_else(|| ExecError::Runtime("downcast BooleanArray failed".into()))?;
            Ok(Value::Bool(arr.value(row)))
        }
        DataType::Int8 => {
            let arr = array
                .as_any()
                .downcast_ref::<Int8Array>()
                .ok_or_else(|| ExecError::Runtime("downcast Int8Array failed".into()))?;
            Ok(Value::Number(arr.value(row).into()))
        }
        DataType::Int16 => {
            let arr = array
                .as_any()
                .downcast_ref::<Int16Array>()
                .ok_or_else(|| ExecError::Runtime("downcast Int16Array failed".into()))?;
            Ok(Value::Number(arr.value(row).into()))
        }
        DataType::Int32 => {
            let arr = array
                .as_any()
                .downcast_ref::<Int32Array>()
                .ok_or_else(|| ExecError::Runtime("downcast Int32Array failed".into()))?;
            Ok(Value::Number(arr.value(row).into()))
        }
        DataType::Int64 => {
            let arr = array
                .as_any()
                .downcast_ref::<Int64Array>()
                .ok_or_else(|| ExecError::Runtime("downcast Int64Array failed".into()))?;
            Ok(Value::Number(arr.value(row).into()))
        }
        DataType::UInt8 => {
            let arr = array
                .as_any()
                .downcast_ref::<UInt8Array>()
                .ok_or_else(|| ExecError::Runtime("downcast UInt8Array failed".into()))?;
            Ok(Value::Number(arr.value(row).into()))
        }
        DataType::UInt16 => {
            let arr = array
                .as_any()
                .downcast_ref::<UInt16Array>()
                .ok_or_else(|| ExecError::Runtime("downcast UInt16Array failed".into()))?;
            Ok(Value::Number(arr.value(row).into()))
        }
        DataType::UInt32 => {
            let arr = array
                .as_any()
                .downcast_ref::<UInt32Array>()
                .ok_or_else(|| ExecError::Runtime("downcast UInt32Array failed".into()))?;
            Ok(Value::Number(arr.value(row).into()))
        }
        DataType::UInt64 => {
            let arr = array
                .as_any()
                .downcast_ref::<UInt64Array>()
                .ok_or_else(|| ExecError::Runtime("downcast UInt64Array failed".into()))?;
            Ok(Value::Number(arr.value(row).into()))
        }
        DataType::Float32 => {
            let arr = array
                .as_any()
                .downcast_ref::<Float32Array>()
                .ok_or_else(|| ExecError::Runtime("downcast Float32Array failed".into()))?;
            let v = f64::from(arr.value(row));
            Ok(Number::from_f64(v)
                .map(Value::Number)
                .unwrap_or(Value::Null))
        }
        DataType::Float64 => {
            let arr = array
                .as_any()
                .downcast_ref::<Float64Array>()
                .ok_or_else(|| ExecError::Runtime("downcast Float64Array failed".into()))?;
            Ok(Number::from_f64(arr.value(row))
                .map(Value::Number)
                .unwrap_or(Value::Null))
        }
        DataType::Decimal128(_, scale) => {
            let arr = array
                .as_any()
                .downcast_ref::<Decimal128Array>()
                .ok_or_else(|| ExecError::Runtime("downcast Decimal128Array failed".into()))?;
            let raw = arr.value(row);
            if *scale <= 0 {
                let mult = 10f64.powi(-i32::from(*scale));
                let v = (raw as f64) * mult;
                Ok(Number::from_f64(v)
                    .map(Value::Number)
                    .unwrap_or(Value::Null))
            } else {
                let div = 10f64.powi(i32::from(*scale));
                let v = (raw as f64) / div;
                Ok(Number::from_f64(v)
                    .map(Value::Number)
                    .unwrap_or(Value::Null))
            }
        }
        DataType::Utf8 => {
            let arr = array
                .as_any()
                .downcast_ref::<StringArray>()
                .ok_or_else(|| ExecError::Runtime("downcast StringArray failed".into()))?;
            Ok(Value::String(arr.value(row).to_string()))
        }
        DataType::LargeUtf8 => {
            let arr = array
                .as_any()
                .downcast_ref::<LargeStringArray>()
                .ok_or_else(|| ExecError::Runtime("downcast LargeStringArray failed".into()))?;
            Ok(Value::String(arr.value(row).to_string()))
        }
        DataType::Utf8View => {
            let arr = array
                .as_any()
                .downcast_ref::<StringViewArray>()
                .ok_or_else(|| ExecError::Runtime("downcast StringViewArray failed".into()))?;
            Ok(Value::String(arr.value(row).to_string()))
        }
        DataType::Date32 => {
            let _ = array.as_any().downcast_ref::<Date32Array>();
            let s = array_value_to_string(array, row)
                .map_err(|e| ExecError::DataFusion(e.to_string()))?;
            Ok(Value::String(s))
        }
        DataType::Date64 => {
            let _ = array.as_any().downcast_ref::<Date64Array>();
            let s = array_value_to_string(array, row)
                .map_err(|e| ExecError::DataFusion(e.to_string()))?;
            Ok(Value::String(s))
        }
        DataType::Timestamp(_, _) => {
            let _ = (
                array.as_any().downcast_ref::<TimestampSecondArray>(),
                array.as_any().downcast_ref::<TimestampMillisecondArray>(),
                array.as_any().downcast_ref::<TimestampMicrosecondArray>(),
                array.as_any().downcast_ref::<TimestampNanosecondArray>(),
            );
            let s = array_value_to_string(array, row)
                .map_err(|e| ExecError::DataFusion(e.to_string()))?;
            Ok(Value::String(s))
        }
        _ => {
            let s = array_value_to_string(array, row)
                .map_err(|e| ExecError::DataFusion(e.to_string()))?;
            Ok(Value::String(s))
        }
    }
}

fn format_cell_value(val: &Value) -> String {
    match val {
        Value::Null => "NULL".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(_) | Value::Object(_) => val.to_string(),
    }
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}
