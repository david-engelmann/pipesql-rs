//! PyO3 Python bindings for `pipesql-rs`.

use pipesql_core::{
    check as core_check, compile as core_compile, format_sql as core_format_sql, CompileOptions,
    Dialect, PipeDialect,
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

/// Validate a Pipe SQL string against `dialect` (`databricks` or `googlesql`).
#[pyfunction]
#[pyo3(signature = (sql, dialect = "databricks"))]
fn check(sql: &str, dialect: &str) -> PyResult<()> {
    let source = parse_pipe_dialect(dialect)?;
    core_check(sql, source).map_err(|e| PyValueError::new_err(e.to_string()))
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

/// Deterministically format a Pipe SQL query string.
#[pyfunction]
fn format_sql(sql: &str) -> PyResult<String> {
    core_format_sql(sql).map_err(|e| PyValueError::new_err(e.to_string()))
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
    m.add_function(wrap_pyfunction!(compile, m)?)?;
    m.add_function(wrap_pyfunction!(format_sql, m)?)?;
    m.add_function(wrap_pyfunction!(run, m)?)?;
    Ok(())
}
