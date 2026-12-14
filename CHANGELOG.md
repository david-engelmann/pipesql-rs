# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-13

### Added
- **Core Compiler (`pipesql-core`):**
  - Zero-async, zero-DataFusion, zero-Python recursive-descent compiler with byte + line/column span tracking and `miette` diagnostics.
  - Full Pipe SQL (`|>`) operator support: `FROM`, `SELECT`, `VALUES`, `WITH [RECURSIVE]`, `WHERE`, `EXTEND`, `SET`, `DROP`, `RENAME`, `AS`, `AGGREGATE`, `ORDER BY`, `LIMIT`/`OFFSET`, `DISTINCT`, `JOIN`, `UNION`/`INTERSECT`/`EXCEPT`, `WINDOW`, `TABLESAMPLE`, `PIVOT`, `UNPIVOT`, and `CALL`.
  - Dialect-aware validation (`databricks` default vs `googlesql`) via `pipesql_core::check` and `CompileOptions.source_dialect`, rejecting GoogleSQL-only forms (`|> DISTINCT`, `|> RENAME`, `|> WINDOW`, multi-branch `|> UNION/INTERSECT/EXCEPT (a), (b)`) under `databricks` with Databricks-verified rewrite suggestions.
  - Multi-dialect SQL lowering targets: `datafusion`, `duckdb`, and `ansi`.
  - Deterministic, idempotent Pipe SQL formatter (`pipesql_core::format_sql`) backed by `proptest` round-trip and no-panic fuzz tests.
- **Local Execution & Diff Harness (`pipesql-exec`):**
  - Embedded Apache DataFusion 55 + Delta Lake (`deltalake` 1.1) local query runner supporting Parquet, CSV, JSON, and Delta Lake tables.
  - Differential verification harness comparing row values, ordering sensitivity, nullability, timestamp formatting, column type families, and Databricks error classes (`PARSE_SYNTAX_ERROR`, SQLSTATE `42601`).
  - Proven **122/122** offline conformance against captured Databricks SQL Warehouse responses (`tests/differential/databricks_live`).
- **CLI (`pipesql-cli`):**
  - Subcommands: `compile`, `check`, `run`, `fmt`, `explain`, and `diff` with `--dialect`/`--pipe-dialect`, `--strict-types`, `--markdown-report`, and CI/pre-commit exit codes (`0`, `1`, `2`).
  - `.pre-commit-hooks.yaml` for `pipesql check` and `pipesql fmt --check`.
- **Python Bindings (`pipesql-py`):**
  - `PyO3` + `maturin` package (`pipesql`) exposing `check`, `compile`, `format_sql`, and `run`, complete with PEP 561 `py.typed` marker and `.pyi` type stubs.
- **Capture Security & Supply Chain:**
  - `scripts/capture_databricks.py` with hardened secret scrubber, `--dry-run`, opt-in `--stop-warehouse` (safe default `--no-stop-warehouse`), and `--verify-scrub` CI leak detection.
  - `deny.toml`, `CHANGELOG.md`, `CONTRIBUTING.md`, `SECURITY.md`, and GitHub Actions CI + release workflows.
