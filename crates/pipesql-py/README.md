# pipesql-rs

[![CI](https://github.com/david-engelmann/pipesql-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/david-engelmann/pipesql-rs/actions/workflows/ci.yml)
[![PyPI](https://img.shields.io/pypi/v/pipesql-rs.svg)](https://pypi.org/project/pipesql-rs/)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/david-engelmann/pipesql-rs/blob/main/LICENSE)

`pipesql-rs` is a native Rust compiler, dialect validator, deterministic formatter, and Apache DataFusion local query runner for Databricks SQL and GoogleSQL Pipe Syntax (`|>`). Built for data engineers and platform teams adopting pipe SQL, it catches syntax and Databricks dialect incompatibilities locally in Python or CI, lowers pipe queries to standard SQL (`datafusion`, `duckdb`, or `ansi`), and executes queries locally against Parquet, CSV, JSON, and Delta Lake tables—proven **122/122** compatible against live scrubbed Databricks SQL Warehouse fixtures.

> Not affiliated with or endorsed by Databricks.

## Install

```bash
# Universal cp39-abi3 wheels for Linux (x86_64/aarch64), macOS (arm64/x86_64), and Windows (x86_64) — CPython 3.9+
pip install pipesql-rs
```

## Quickstart

`pipesql-rs` exports the `pipesql` module with full PEP 561 type stubs (`py.typed` and `pipesql/__init__.pyi`):

```python
import pipesql

# Validate Pipe SQL for Databricks compatibility (raises ValueError on violation)
pipesql.check("FROM events |> WHERE status = 'DENY'", dialect="databricks")

# Auto-rewrite GoogleSQL-only pipe operators for Databricks
rewritten = pipesql.rewrite("FROM events |> RENAME status AS decision")
print(rewritten, end="")

# Format Pipe SQL deterministically (supports multi-statement scripts)
formatted = pipesql.format_sql("from events |> where status='DENY' |> select agent_id")
print(formatted, end="")

# Compile Pipe SQL to DataFusion, DuckDB, or ANSI SQL
sql = pipesql.compile(
    "FROM events |> WHERE status = 'DENY' |> SET latency_ms = latency_ms * 2",
    dialect="duckdb",
    pipe_dialect="databricks",
    pretty=True,
)
print(sql)

# Inspect pipe stages, compiled SQL, and optional DataFusion plans
info = pipesql.explain(
    "FROM events |> WHERE status = 'DENY' |> LIMIT 3",
    tables={"events": "tests/fixtures/data/events.parquet"},
)
print(info["stage_count"], info["stages"])

# Execute locally over Parquet or Delta Lake tables and return list[dict]
rows = pipesql.run(
    "FROM events |> WHERE status = 'DENY' |> AGGREGATE COUNT(*) AS denials GROUP BY agent_id |> ORDER BY denials DESC",
    tables={"events": "tests/fixtures/data/events.parquet"},
    dialect="databricks",
)
print(rows)
```

## Dialects

- **Source validation dialects (`pipe_dialect` / `dialect` on `check` & `run`):** `databricks` (default) and `googlesql`.
  - Under `databricks`, GoogleSQL-only pipe forms (`|> DISTINCT`, `|> RENAME`, `|> WINDOW`, multi-branch `|> UNION/INTERSECT/EXCEPT (a), (b)`) fail fast with actionable rewrite hints verified against Databricks SQL.
- **Target lowering dialects (`dialect` on `compile`):** `datafusion`, `duckdb`, and `ansi`.

## Links

- Repository: https://github.com/david-engelmann/pipesql-rs
- Databricks Compatibility Report: https://github.com/david-engelmann/pipesql-rs/blob/main/COMPATIBILITY.md
- Changelog: https://github.com/david-engelmann/pipesql-rs/blob/main/CHANGELOG.md
