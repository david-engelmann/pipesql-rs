# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.2] - 2026-12-21

### Security
- **Upgraded `pyo3` from `0.23.5` to `0.30.1` (`crates/pipesql-py`):**
  - Migrated `py.allow_threads` calls to `py.detach`, resolving all 3 Dependabot security alerts (`GHSA-36hh-v3qg-5jq4`, `GHSA-chgr-c6px-7xpp`, `GHSA-pph8-gcv7-4qj5`).

### Changed
- **Dependency & CI Updates:**
  - Updated `tokio` to `1.55.0` across the Rust workspace and `crates/pipesql-py`.
  - Upgraded GitHub Actions workflows to `actions/checkout@v7`, `actions/setup-python@v7`, `actions/upload-artifact@v7`, and `actions/download-artifact@v8`.
  - Configured Dependabot to ignore `dtolnay/rust-toolchain` so the MSRV `1.95.0` job stays pinned.

## [0.2.1] - 2026-12-21

### Added
- **LSP Completions & Multi-Statement Hover (`pipesql lsp`):**
  - Added dialect-aware `textDocument/completion` (`>` and space triggers) returning Databricks-supported pipe operators under `databricks` and GoogleSQL-only operators (`DISTINCT`, `RENAME`, `WINDOW`) under `googlesql`.
  - Upgraded `textDocument/hover` to parse, validate, and preview multi-statement `;`-separated `.sql` scripts.
- **Cross-Platform CI & Release Matrix (Linux ARM64 & Windows x64):**
  - Added `windows-latest` to the CI Rust and Python matrices, plus `aarch64-unknown-linux-gnu` (`ubuntu-24.04-arm`) and `x86_64-pc-windows-msvc` (`windows-latest`) release archives and `cp39-abi3` PyPI wheels.
  - Added Windows `\\?\` extended-length path stripping for local Delta Lake `file://` URL registration in `pipesql-exec`.
- **Repository & Supply-Chain Polish:**
  - Added `.github/dependabot.yml` (weekly updates for workspace Cargo, `pipesql-py` Cargo, and GitHub Actions).
  - Added `pipesql-fix` hook to `.pre-commit-hooks.yaml` and expanded `deny.toml` targets to include `aarch64-unknown-linux-gnu` and `x86_64-pc-windows-msvc`.
  - Automated GitHub Release notes extraction from `CHANGELOG.md` in `.github/workflows/release.yml`.
  - Added Editor Setup snippets (Neovim, Helix, Zed, VS Code) to `README.md`.

### Fixed
- **crates.io & PyPI Metadata Polish:**
  - Added `homepage` across all crates (`pipesql-core`, `pipesql-exec`, `pipesql-cli`, `pipesql-py`) and pointed `pipesql-cli` `documentation` to the GitHub README instead of the docs.rs "not a library" page.
  - Converted all relative repository file links in `README.md` to absolute GitHub URLs so links work identically on GitHub and crates.io.
  - Added `Documentation`, OS classifiers, Python `3.9`–`3.13` classifiers, and `Typing :: Typed` to `crates/pipesql-py/pyproject.toml`.

## [0.2.0] - 2026-12-14

### Added
- **AST Dialect Auto-Rewriter (`pipesql-core::rewrite`, `pipesql check --fix`, `pipesql.rewrite()`):**
  - Losslessly rewrites GoogleSQL-only constructs (`|> DISTINCT` -> `|> SELECT DISTINCT *`, `|> RENAME` -> `|> EXTEND ... |> DROP ...`, `|> WINDOW` -> `|> EXTEND`, and multi-branch `|> UNION/INTERSECT/EXCEPT (a), (b)` -> chained single-branch stages) across CTEs and nested subqueries.
  - Proven DataFusion result-equivalent across all 17 GoogleSQL-only Databricks differential corpus fixtures.
- **Schema-Aware DataFusion `PIVOT` Lowering (`compile_with_schemas`, `LocalEngine::collect_registered_schemas`):**
  - Automatically tracks table and pipeline column schemas from registered DataFusion Parquet, CSV, JSON, and Delta Lake tables so `FROM tbl |> ... |> PIVOT (...)` executes directly without requiring a preceding `|> SELECT` stage.
- **Multi-Statement Script Support (`parse_script`, `format_script`, `check_script`, `rewrite_script`):**
  - Supports semicolon-separated multi-query `.sql` scripts across `pipesql check`, `pipesql check --fix`, `pipesql fmt`, `pipesql-core`, and the Python API.
- **Built-In Language Server (`pipesql lsp`):**
  - Zero-dependency stdio JSON-RPC LSP server providing live dialect diagnostics (`textDocument/publishDiagnostics`), deterministic script formatting (`textDocument/formatting`), compiled SQL hover previews (`textDocument/hover`), and one-click Databricks quick-fix code actions (`textDocument/codeAction`).
- **Python API Parity & Universal `abi3` Wheels:**
  - Added `pipesql.rewrite(sql, dialect="databricks")` and `pipesql.explain(sql, tables=None, dialect="databricks")` with full PEP 561 `ExplainResult` type stubs.
  - Enabled PyO3 `abi3-py39` so PyPI wheels support CPython 3.9+ out of the box.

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
