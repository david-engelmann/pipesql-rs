<p align="center">
  <a href="https://pipesql.localhouse.dev">
    <img src="https://raw.githubusercontent.com/david-engelmann/pipesql-rs/main/docs/images/hero-banner.png" alt="pipesql-rs — Databricks & GoogleSQL Pipe Syntax (|>) Compiler in Rust" width="100%" />
  </a>
</p>

<p align="center">
  <a href="https://pipesql.localhouse.dev"><img src="https://img.shields.io/badge/Live%20WASM%20Playground-pipesql.localhouse.dev-10b981?style=flat-square" alt="Live WASM Playground" /></a>
  <a href="https://github.com/david-engelmann/pipesql-rs/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/david-engelmann/pipesql-rs/ci.yml?branch=main&style=flat-square&label=CI" alt="CI" /></a>
  <a href="https://crates.io/crates/pipesql-cli"><img src="https://img.shields.io/crates/v/pipesql-cli?style=flat-square&color=f97316" alt="crates.io" /></a>
  <a href="https://pypi.org/project/pipesql-rs/"><img src="https://img.shields.io/pypi/v/pipesql-rs?style=flat-square&color=0ea5e9" alt="PyPI" /></a>
  <a href="https://docs.rs/pipesql-core"><img src="https://img.shields.io/docsrs/pipesql-core?style=flat-square" alt="docs.rs" /></a>
  <a href="https://github.com/david-engelmann/pipesql-rs/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-3b82f6?style=flat-square" alt="License: MIT" /></a>
</p>

<p align="center">
  <a href="https://pipesql.localhouse.dev"><strong>Live WASM Playground</strong></a> &nbsp;&middot;&nbsp;
  <a href="#install">Quickstart</a> &nbsp;&middot;&nbsp;
  <a href="#architecture">Architecture</a> &nbsp;&middot;&nbsp;
  <a href="https://github.com/david-engelmann/pipesql-rs/blob/main/COMPATIBILITY.md">Compatibility</a> &nbsp;&middot;&nbsp;
  <a href="https://localhouse.dev"><strong>localhouse.dev</strong></a>
</p>

`pipesql-rs` is a native Rust compiler, dialect validator, deterministic formatter, Apache DataFusion local query runner, CLI, and Python (`PyO3`) library for Databricks SQL and GoogleSQL Pipe Syntax (`|>`). Built for data engineers and platform teams adopting pipe SQL, it catches syntax and Databricks dialect incompatibilities locally in CI or pre-commit hooks, lowers pipe queries to standard SQL (`datafusion`, `duckdb`, or `ansi`), and executes queries locally against Parquet, CSV, JSON, and Delta Lake tables—proven **122/122** compatible against live scrubbed Databricks SQL Warehouse fixtures.

> Not affiliated with or endorsed by Databricks.

## Architecture

```
Pipe SQL Source
  -> pipesql-core::lexer     (spanned tokens with byte + line/column offsets)
  -> pipesql-core::parser    (recursive-descent AST, multi-statement scripts, CTEs, subqueries)
  -> pipesql-core::validate  (source dialect validation: databricks | googlesql)
  -> pipesql-core::rewrite   (AST auto-rewriter for Databricks compatibility)
  -> pipesql-core::fmt       (lossless, idempotent Pipe SQL formatter)
  -> pipesql-core::lower     (schema-aware & multi-dialect lowering: datafusion | duckdb | ansi)
  -> pipesql-exec            (embedded Apache DataFusion 55 + delta-rs 1.1 local runner & diff harness)
  -> pipesql-cli             (CLI + stdio Language Server `pipesql lsp`)
```

`pipesql-core` has zero `tokio`, `datafusion`, `deltalake`, or `pyo3` dependencies so downstream Rust crates can embed the compiler with minimal compile time.

## Install

```bash
# Fast SHA-256 verified prebuilt binary (Linux x86_64/aarch64, macOS arm64/x86_64)
curl -fsSL https://get.localhouse.dev/pipesql | sh

# Or install the `pipesql` CLI from crates.io (Rust >= 1.95)
cargo install pipesql-cli

# Or install Python bindings from PyPI (Linux x86_64/aarch64, macOS arm64/x86_64, Windows x86_64 — abi3 CPython 3.9+ wheels)
pip install pipesql-rs

# Or download prebuilt CLI archives (Linux x86_64/aarch64, macOS arm64/x86_64, Windows x86_64) from GitHub Releases:
# https://github.com/david-engelmann/pipesql-rs/releases/tag/v0.2.2

# Or build from source inside a cloned repository
cargo install --path crates/pipesql-cli
cargo run -p pipesql-cli -- --help
pip install maturin && maturin develop --manifest-path crates/pipesql-py/Cargo.toml
```

> **macOS note:** If Homebrew `rustc` is earlier on your `PATH` than rustup, prepend `export PATH="$HOME/.cargo/bin:$PATH"`.
>
> **Release automation:** Tagging `v*` triggers [`.github/workflows/release.yml`](https://github.com/david-engelmann/pipesql-rs/blob/main/.github/workflows/release.yml) to build cross-platform CLI archives (Linux `x86_64`/`aarch64`, macOS `arm64`/`x86_64`, Windows `x86_64`), upload universal `cp39-abi3` PyPI wheels via PyPI Trusted Publishing, and publish `pipesql-core`, `pipesql-exec`, and `pipesql-cli` to crates.io via OIDC.

## Quickstart (CLI)

Validate a query for Databricks compatibility, compile it to standard SQL, and run it locally over Parquet/Delta Lake fixtures:

```bash
# 1. Validate against Databricks SQL rules (default dialect: databricks)
pipesql check -e "FROM events |> WHERE status = 'DENY' |> AGGREGATE COUNT(*) AS denials GROUP BY agent_id"

# 2. Catch GoogleSQL-only syntax before sending to Databricks (or auto-rewrite with --fix)
pipesql check --dialect databricks -e "FROM events |> RENAME status AS decision"
pipesql check --dialect databricks --fix -e "FROM events |> RENAME status AS decision"

# 3. Compile Pipe SQL into standard SQL (datafusion | duckdb | ansi)
pipesql compile --dialect datafusion -e "FROM events |> WHERE status = 'DENY' |> DROP ts_epoch"

# 4. Run locally against Parquet or Delta Lake tables
pipesql run --table events=tests/fixtures/data/events.parquet \
  --format table \
  -e "FROM events |> WHERE status = 'DENY' |> AGGREGATE COUNT(*) AS denials GROUP BY agent_id |> ORDER BY denials DESC"

# 5. Format Pipe SQL scripts deterministically (or verify in CI with --check)
pipesql fmt --check tests/fixtures/queries/core_pipes.sql

# 6. Verify compatibility offline against 122 scrubbed live Databricks fixtures
pipesql diff --fixtures tests/differential/databricks_live --dialect databricks --strict-column-order

# 7. Launch the built-in stdio Language Server Protocol (LSP) server for editors
pipesql lsp --dialect databricks
```

Sample output from a fresh-clone run (`pipesql compile`, `pipesql run`, and `pipesql diff`):

```text
$ pipesql compile --dialect datafusion -e "FROM events |> WHERE status = 'DENY' |> DROP ts_epoch"
WITH __pipe_0 AS (
  SELECT * FROM events
),
__pipe_1 AS (
  SELECT * FROM __pipe_0 AS events WHERE status = 'DENY'
)
SELECT * EXCLUDE (ts_epoch) FROM __pipe_1 AS events

$ pipesql run --table events=tests/fixtures/data/events.parquet --format table \
  -e "FROM events |> WHERE status = 'DENY' |> AGGREGATE COUNT(*) AS denials GROUP BY agent_id |> ORDER BY denials DESC"
+----------+---------+
| agent_id | denials |
+----------+---------+
| a2       | 3       |
| a1       | 2       |
| a3       | 1       |
| a4       | 1       |
+----------+---------+
(4 rows)

$ pipesql diff --fixtures tests/differential/databricks_live --dialect databricks --strict-column-order
...
Differential Summary: 122/122 passed (0 failed)
```

## Quickstart (Python)

The `pipesql-rs` Python package (`import pipesql`) includes PEP 561 type information (`py.typed` and `pipesql/__init__.pyi`).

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

Sample output from a fresh-clone Python run:

```text
FROM events
|> EXTEND status AS decision
|> DROP status
FROM events
|> WHERE status = 'DENY'
|> SELECT agent_id
WITH __pipe_0 AS (
  SELECT * FROM events
),
__pipe_1 AS (
  SELECT * FROM __pipe_0 AS events WHERE status = 'DENY'
)
SELECT * REPLACE (latency_ms * 2 AS latency_ms) FROM __pipe_1 AS events
2 ['WHERE', 'LIMIT']
[{'agent_id': 'a2', 'denials': 3}, {'agent_id': 'a1', 'denials': 2}, {'agent_id': 'a3', 'denials': 1}, {'agent_id': 'a4', 'denials': 1}]
```

## Quickstart (Rust Library — `pipesql-core`)

Embed the pure compiler in downstream Rust projects without pulling in `tokio`, `datafusion`, or Python:

```rust
use pipesql_core::{check, compile, CompileOptions, PipeDialect};

fn main() -> Result<(), pipesql_core::CompileError> {
    let sql = "FROM events |> WHERE status = 'DENY' |> DROP ts_epoch";
    check(sql, PipeDialect::Databricks)?;
    let lowered = compile(sql, &CompileOptions::default())?;
    assert!(lowered.contains("SELECT * EXCLUDE (ts_epoch)"));
    Ok(())
}
```

## Editor Setup (`pipesql lsp`)

`pipesql` ships a zero-dependency stdio JSON-RPC Language Server with live dialect diagnostics, formatting, dialect-aware operator completions (`>` / space), multi-statement hover SQL previews, and Databricks quick-fix code actions:

- **Neovim (`nvim-lspconfig`):**
  ```lua
  vim.lsp.config("pipesql", {
    cmd = { "pipesql", "lsp", "--dialect", "databricks" },
    filetypes = { "sql" },
    root_markers = { ".git" },
  })
  vim.lsp.enable("pipesql")
  ```
- **Helix (`~/.config/helix/languages.toml`):**
  ```toml
  [[language]]
  name = "sql"
  language-servers = ["pipesql"]

  [language-server.pipesql]
  command = "pipesql"
  args = ["lsp", "--dialect", "databricks"]
  ```
- **Zed (`settings.json`):**
  ```json
  { "lsp": { "pipesql": { "binary": { "path": "pipesql", "arguments": ["lsp", "--dialect", "databricks"] } } } }
  ```
- **VS Code:** Use any generic LSP client extension pointing at `pipesql lsp --dialect databricks` for `sql` documents.

## CI & Pre-Commit Integration

Use [`.pre-commit-hooks.yaml`](https://github.com/david-engelmann/pipesql-rs/blob/main/.pre-commit-hooks.yaml) in downstream repositories:

```yaml
repos:
  - repo: https://github.com/david-engelmann/pipesql-rs
    rev: v0.2.2
    hooks:
      - id: pipesql-check
      - id: pipesql-fix   # optional: auto-rewrite GoogleSQL-only operators
      - id: pipesql-fmt
```

Documented exit codes for `pipesql`:
- `0`: Success (valid syntax/dialect, clean `fmt --check`, or all `diff` fixtures passed)
- `1`: Syntax error, `--dialect` validation failure, `fmt --check` diff, or `diff` mismatch
- `2`: Invalid CLI arguments or I/O error

## Feature & Compatibility Matrix

All **122/122** fixtures captured from a Databricks Serverless SQL Warehouse pass offline verification (`pipesql diff --fixtures tests/differential/databricks_live --dialect databricks --strict-column-order`). See [COMPATIBILITY.md](https://github.com/david-engelmann/pipesql-rs/blob/main/COMPATIBILITY.md) for the full fixture breakdown.

| Construct / Operator | `databricks` Source | `googlesql` Source | Lowering (`datafusion` / `duckdb` / `ansi`) | Notes |
|---|---|---|---|---|
| `FROM <table> / (<subquery>) / <tvf()>` | Yes | Yes | Yes | Leading `FROM` without leading `SELECT` |
| `SELECT ...` / `VALUES ...` base | Yes | Yes | Yes | Standard SQL base followed by `\|>` stages |
| `WITH [RECURSIVE] ...` & nested pipe subqueries | Yes | Yes | Yes | Globally unique `__pipe_N` CTE lowering |
| `\|> WHERE <pred>` | Yes | Yes | Yes | Chained filtering |
| `\|> SELECT [DISTINCT] <items>` | Yes | Yes | Yes | Implicit & explicit `AS` aliases |
| `\|> EXTEND <items>` | Yes | Yes | Yes | Appends computed columns |
| `\|> SET <col = expr>, ...` | Yes | Yes | `* REPLACE` / `* EXCEPT` | In-place column updates |
| `\|> DROP <cols>` | Yes | Yes | `* EXCLUDE` / `* EXCEPT` | Removes columns |
| `\|> AS <alias>` | Yes | Yes | Yes | Table alias across stages |
| `\|> AGGREGATE <aggs> [GROUP BY <keys>]` | Yes | Yes | Yes | Ungrouped & grouped aggregations |
| `\|> ORDER BY` / `\|> LIMIT` / `\|> OFFSET` | Yes | Yes | Yes | Supports `NULLS FIRST\|LAST` |
| `\|> JOIN` (`INNER`, `LEFT`, `RIGHT`, `FULL`, `CROSS`, `SEMI`, `ANTI`, `NATURAL`) | Yes | Yes | Yes | Table/subquery joins |
| `\|> UNION / INTERSECT / EXCEPT` (single branch / chained) | Yes | Yes | Yes | Chained stages supported in both dialects |
| `\|> UNION / INTERSECT / EXCEPT (a), (b)` (multi-branch) | **Rejected** | Yes | Yes | Databricks rewrite: chain `\|> UNION ALL (...)` |
| `\|> DISTINCT` | **Rejected** | Yes | Yes | Databricks rewrite: `\|> SELECT DISTINCT *` |
| `\|> RENAME <old [AS] new>` | **Rejected** | Yes | Yes | Databricks rewrite: `\|> EXTEND old AS new \|> DROP old` |
| `\|> WINDOW <expr OVER (...) AS alias>` | **Rejected** | Yes | Yes | Databricks rewrite: `\|> EXTEND <expr> OVER (...) AS alias` |
| `\|> PIVOT (<agg> FOR <col> IN (...))` | Yes | Yes | Conditional agg / native | Schema-aware in DataFusion when tables are registered |
| `\|> UNPIVOT ([INCLUDE\|EXCLUDE NULLS] <val> FOR <name> IN (...))` | Yes | Yes | `UNION ALL` / native | Supported across all dialects |
| `\|> TABLESAMPLE (<amt> PERCENT\|ROWS) [REPEATABLE (seed)]` | Yes | Yes | `random()` / native | Approximate sampling in DataFusion |
| `\|> CALL <tvf(args)> [AS alias]` | Yes | Yes | Dialect TVF syntax | Local runner executes registered DataFusion tables/TVFs |

## Known Limitations

- **GoogleSQL-only operators under `--dialect databricks`:** Databricks SQL rejects `|> DISTINCT`, `|> RENAME`, `|> WINDOW`, and multi-branch `|> UNION/INTERSECT/EXCEPT (a), (b)` with `PARSE_SYNTAX_ERROR` (`42601`). Under the default `databricks` dialect, `pipesql` rejects these with `miette` rewrite hints—and can auto-rewrite them via `pipesql check --fix`, `pipesql.rewrite()`, or editor LSP quick fixes; pass `--dialect googlesql` if targeting GoogleSQL.
- **`|> PIVOT` in DataFusion lowering:** Local execution (`pipesql run`, `pipesql explain`, `pipesql.run()`, `pipesql.explain()`) and `compile_with_schemas` introspect registered Parquet/CSV/JSON/Delta table schemas so `FROM t |> ... |> PIVOT (...)` executes directly without a preceding `|> SELECT`. In schema-less standalone `pipesql compile --dialect datafusion`, `PIVOT` still requires a preceding `|> SELECT <group_cols>, <pivot_col>, <val_col>` stage (whereas `duckdb` and `ansi` emit native `PIVOT`).
- **`|> TABLESAMPLE` in DataFusion:** DataFusion has no built-in `TABLESAMPLE` SQL clause, so `datafusion` lowering rewrites `PERCENT` sampling via `random()` predicates (`0 PERCENT` and `100 PERCENT` are exact; intermediate percentages are approximate).
- **Numeric literal division typing:** Databricks types expressions such as `latency_ms / 1000.0` as `DECIMAL`, whereas DataFusion produces `Float64`. `pipesql diff` checks compatible type families by default; pass `--strict-types` to enforce exact type names.
- **Custom Databricks/Unity Catalog TVFs (`|> CALL`):** Compilation succeeds across dialects, while local DataFusion execution requires built-in functions or locally registered tables.

## Safe Fixture Recording

Do not commit live Databricks credentials, warehouse IDs, statement IDs, or workspace hostnames. When capturing or auditing fixtures with `scripts/capture_databricks.py`:

```bash
# 1. Always validate corpus SQL and DDL offline first
python3 scripts/capture_databricks.py --dry-run

# 2. When capturing against a shared SQL warehouse, never stop the warehouse automatically,
#    and isolate temporary tables in a dedicated test schema:
python3 scripts/capture_databricks.py \
  --catalog workspace \
  --schema agent_pipesql \
  --no-stop-warehouse

# 3. Verify zero secret/host/ID leaks before committing any fixtures or reports
python3 scripts/capture_databricks.py --verify-scrub tests/differential
python3 scripts/capture_databricks.py --verify-scrub COMPATIBILITY.md
```

See [DATABRICKS_CAPTURE.md](https://github.com/david-engelmann/pipesql-rs/blob/main/DATABRICKS_CAPTURE.md) and [SECURITY.md](https://github.com/david-engelmann/pipesql-rs/blob/main/SECURITY.md) for details on the secret scrubber and capture workflow.

## Roadmap

- **v0.1.0 (Shipped):** Zero-dependency `pipesql-core` compiler & formatter, `databricks` (default) and `googlesql` dialect validation, `datafusion` / `duckdb` / `ansi` lowering, local DataFusion + Delta Lake execution, CLI (`check`, `compile`, `run`, `fmt`, `explain`, `diff`), PEP 561 Python bindings (`pipesql-rs`), pre-commit hooks, and **122/122** verified offline conformance against live Databricks fixtures, published to crates.io and PyPI via OIDC Trusted Publishing.
- **v0.2.0 (Shipped):** AST dialect auto-rewriter (`pipesql check --fix`, `pipesql.rewrite()`), schema-aware DataFusion `PIVOT` lowering (direct `FROM tbl |> ... |> PIVOT (...)` without a preceding `SELECT`), multi-statement `.sql` script support (`parse_script`, `format_script`, `check_script`, `rewrite_script`), built-in stdio Language Server (`pipesql lsp` with diagnostics, formatting, hover SQL preview, and quick fixes), Python `explain()` API, and `abi3-py39` universal Python 3.9+ wheels.
- **v0.2.1 (Shipped):** Dialect-aware LSP completions, multi-statement LSP hover previews, Linux `aarch64` & Windows `x86_64` CI/release binaries and `cp39-abi3` wheels, Windows Delta path handling, Dependabot & `pipesql-fix` pre-commit hook, automated `CHANGELOG.md` release notes, crates.io/PyPI metadata polish, and editor setup docs.
- **v0.2.2 (Current):** Upgraded `pyo3` to `0.30.1` (`0` open Dependabot security alerts), updated `tokio` to `1.55.0`, upgraded GitHub Actions workflows, and pinned MSRV in Dependabot.
- **v0.3.0 (Planned):** Richer `CALL` table-valued function extensibility, dbt / SQLMesh pre-flight validation plugins, VS Code extension wrapping `pipesql lsp`, and expanded Databricks Unity Catalog metadata integration.

## Part of [localhouse.dev](https://localhouse.dev)

*LocalStack for the Modern Lakehouse* — offline-first Rust tools for testing Databricks, Delta Lake, and Iceberg workloads in CI with zero cloud credentials:

- [`zerobus-local`](https://zerobus.localhouse.dev) ([GitHub](https://github.com/david-engelmann/zerobus-local)) — Wire-compatible Databricks Zerobus Ingest daemon landing ACID Delta Lake tables.
- [`opensharing-rs`](https://opensharing.localhouse.dev) ([GitHub](https://github.com/david-engelmann/opensharing-rs)) — Native Rust OpenSharing v2 &amp; Delta Sharing server, async Arrow client, and CLI.
- [`icegauge`](https://icegauge.localhouse.dev) ([GitHub](https://github.com/david-engelmann/icegauge)) — Multi-engine Apache Iceberg REST conformance suite and token-scrubbing VCR replay proxy.
- [`lakewatch-local`](https://lakewatch.localhouse.dev) ([GitHub](https://github.com/david-engelmann/lakewatch-local)) — Offline Detection-as-Code runtime, Sigma compiler, and MITRE ATT&amp;CK/ATLAS analyzer.

## Documentation & License

- [COMPATIBILITY.md](https://github.com/david-engelmann/pipesql-rs/blob/main/COMPATIBILITY.md) — 122/122 Databricks differential verification report and dialect notes
- [SPEC.md](https://github.com/david-engelmann/pipesql-rs/blob/main/SPEC.md) — Compiler pipeline, CLI exit code contract, and Python API
- [CHANGELOG.md](https://github.com/david-engelmann/pipesql-rs/blob/main/CHANGELOG.md) — Release notes (Keep a Changelog format)
- [CONTRIBUTING.md](https://github.com/david-engelmann/pipesql-rs/blob/main/CONTRIBUTING.md) — Architecture invariants and dev setup
- [SECURITY.md](https://github.com/david-engelmann/pipesql-rs/blob/main/SECURITY.md) — Vulnerability reporting and secret scrubber guarantees
- [LICENSE](https://github.com/david-engelmann/pipesql-rs/blob/main/LICENSE) — MIT License
