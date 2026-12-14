//! PyO3 Python bindings for `pipesql-rs`.

use pipesql_core::{
    check_script, compile as core_compile, format_script, rewrite_script, CompileOptions, Dialect,
    PipeDialect,
};
use pipesql_exec::LocalEngine;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};
use serde_json::Value;
use std::collections::HashMap;

fn parse_dialect(dialect: &str) -> PyResult<Dialect> {
    match dialect.trim().to_ascii_lowercase().as_str() {
        "datafusion" => Ok(Dialect::DataFusion),
        "duckdb" => Ok(Dialect::DuckDb),
        "ansi" => Ok(Dialect::Ansi),
        other => Err(PyValueError::new_err(format!(
            "unsupported dialect `{other}`; expected one of: datafusion, duckdb, ansi"
        ))),
    }
}

fn parse_pipe_dialect(dialect: &str) -> PyResult<PipeDialect> {
    match dialect.trim().to_ascii_lowercase().as_str() {
        "databricks" => Ok(PipeDialect::Databricks),
        "googlesql" => Ok(PipeDialect::GoogleSql),
        other => Err(PyValueError::new_err(format!(
            "unsupported pipe dialect `{other}`; expected one of: databricks, googlesql"
        ))),
    }
}

/// Validate a Pipe SQL query or script against `dialect` (`databricks` or `googlesql`).
#[pyfunction]
#[pyo3(signature = (sql, dialect = "databricks"))]
fn check(sql: &str, dialect: &str) -> PyResult<()> {
    let source = parse_pipe_dialect(dialect)?;
    check_script(sql, source).map_err(|e| PyValueError::new_err(e.to_string()))
}

/// Auto-rewrite GoogleSQL-only constructs (`DISTINCT`, `RENAME`, `WINDOW`, multi-branch set ops)
/// into dialect-compatible Pipe SQL (`databricks` or `googlesql`).
#[pyfunction]
#[pyo3(signature = (sql, dialect = "databricks"))]
fn rewrite(sql: &str, dialect: &str) -> PyResult<String> {
    let target = parse_pipe_dialect(dialect)?;
    let (rewritten, _count) =
        rewrite_script(sql, target).map_err(|e| PyValueError::new_err(e.to_string()))?;
    Ok(rewritten)
}

/// Compile a Pipe SQL string into standard SQL for `dialect` (`datafusion`, `duckdb`, or `ansi`).
#[pyfunction]
#[pyo3(signature = (sql, dialect = "datafusion", pretty = true, pipe_dialect = "databricks"))]
fn compile(sql: &str, dialect: &str, pretty: bool, pipe_dialect: &str) -> PyResult<String> {
    let target = parse_dialect(dialect)?;
    let source = parse_pipe_dialect(pipe_dialect)?;
    core_compile(
        sql,
        &CompileOptions {
            dialect: target,
            source_dialect: source,
            pretty,
        },
    )
    .map_err(|e| PyValueError::new_err(e.to_string()))
}

/// Deterministically format a Pipe SQL query or multi-statement script.
#[pyfunction]
fn format_sql(sql: &str) -> PyResult<String> {
    format_script(sql).map_err(|e| PyValueError::new_err(e.to_string()))
}

/// Inspect compiled DataFusion SQL, pipe stages, and optional logical/physical query plans.
#[pyfunction]
#[pyo3(signature = (sql, tables = None, dialect = "databricks"))]
fn explain(
    py: Python<'_>,
    sql: &str,
    tables: Option<HashMap<String, String>>,
    dialect: &str,
) -> PyResult<Py<PyAny>> {
    let source = parse_pipe_dialect(dialect)?;
    let sql_owned = sql.to_string();
    let table_map = tables.unwrap_or_default();
    let result = py.allow_threads(move || -> Result<pipesql_exec::ExplainResult, String> {
        let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
        rt.block_on(async move {
            let mut engine = LocalEngine::new();
            for (name, path) in table_map {
                engine.register_table(name, path);
            }
            engine
                .explain_with_dialect(&sql_owned, source)
                .await
                .map_err(|e| e.to_string())
        })
    });

    let info = result.map_err(PyValueError::new_err)?;
    let dict = PyDict::new(py);
    dict.set_item("stage_count", info.stage_count)?;
    dict.set_item("stages", info.stages)?;
    dict.set_item("compiled_sql", info.compiled_sql)?;
    dict.set_item("logical_plan", info.logical_plan)?;
    dict.set_item("physical_plan", info.physical_plan)?;
    Ok(dict.into_any().unbind())
}

/// Execute a Pipe SQL query locally over named Parquet, CSV, JSON, or Delta Lake tables.
/// Returns a list of row dictionaries.
#[pyfunction]
#[pyo3(signature = (sql, tables, dialect = "databricks"))]
fn run(
    py: Python<'_>,
    sql: &str,
    tables: HashMap<String, String>,
    dialect: &str,
) -> PyResult<Py<PyAny>> {
    let source = parse_pipe_dialect(dialect)?;
    let sql_owned = sql.to_string();
    let result = py.allow_threads(move || -> Result<pipesql_exec::QueryResult, String> {
        let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
        rt.block_on(async move {
            let mut engine = LocalEngine::new();
            for (name, path) in tables {
                engine.register_table(name, path);
            }
            engine
                .execute_with_dialect(&sql_owned, source)
                .await
                .map_err(|e| e.to_string())
        })
    });

    let query_result = result.map_err(PyValueError::new_err)?;
    let py_rows = PyList::empty(py);
    for row in &query_result.rows {
        let dict = PyDict::new(py);
        for (k, v) in row {
            dict.set_item(k, json_to_py(py, v)?)?;
        }
        py_rows.append(dict)?;
    }
    Ok(py_rows.into_any().unbind())
}

fn json_to_py(py: Python<'_>, value: &Value) -> PyResult<Py<PyAny>> {
    match value {
        Value::Null => Ok(py.None()),
        Value::Bool(b) => Ok(b.into_pyobject(py)?.to_owned().into_any().unbind()),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(i.into_pyobject(py)?.into_any().unbind())
            } else if let Some(u) = n.as_u64() {
                Ok(u.into_pyobject(py)?.into_any().unbind())
            } else if let Some(f) = n.as_f64() {
                Ok(f.into_pyobject(py)?.into_any().unbind())
            } else {
                Ok(n.to_string().into_pyobject(py)?.into_any().unbind())
            }
        }
        Value::String(s) => Ok(s.into_pyobject(py)?.into_any().unbind()),
        Value::Array(items) => {
            let list = PyList::empty(py);
            for item in items {
                list.append(json_to_py(py, item)?)?;
            }
            Ok(list.into_any().unbind())
        }
        Value::Object(map) => {
            let dict = PyDict::new(py);
            for (k, v) in map {
                dict.set_item(k, json_to_py(py, v)?)?;
            }
            Ok(dict.into_any().unbind())
        }
    }
}

/// Native Rust SQL Pipe Syntax compiler and DataFusion execution module.
#[pymodule]
fn _pipesql(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(check, m)?)?;
    m.add_function(wrap_pyfunction!(rewrite, m)?)?;
    m.add_function(wrap_pyfunction!(compile, m)?)?;
    m.add_function(wrap_pyfunction!(format_sql, m)?)?;
    m.add_function(wrap_pyfunction!(explain, m)?)?;
    m.add_function(wrap_pyfunction!(run, m)?)?;
    Ok(())
}
