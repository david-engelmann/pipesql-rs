# Launch Readiness Report — `pipesql-rs` 0.2.0

**Final Verdict:** **Ready** (all core `v0.1.0` + `v0.2.0` capabilities verified offline; live OIDC release automation configured across GitHub Releases, PyPI, and crates.io)

## 1. Baseline vs. 0.1.0 vs. 0.2.0 Comparison

| Metric | Baseline (Pre-Run, 2026-12-13) | 0.1.0 Launch (2026-12-13) | 0.2.0 Release (2026-12-14) |
|---|---|---|---|
| Format check (`cargo fmt`) | PASS | PASS | PASS (`crates` + `crates/pipesql-py`) |
| Clippy (`-D warnings`) | PASS | PASS | PASS (`0` code warnings across workspace & `pipesql-py`) |
| Rust workspace + doc tests | 79 tests | 86 tests | **92 tests** (`87` unit/integration/proptest + `5` doc-tests), 0 failed |
| Python bindings (`maturin` + `pytest`) | Not in CI | 9/9 passed (`cp312`) | **10/10 pytest passed** (`cp39-abi3` universal wheel with `py.typed` + `.pyi`) |
| Rustdoc (`-D warnings`) | PASS | PASS | PASS (`0` doc warnings) |
| Databricks live conformance (`databricks_live`) | 83/100 passed | 122/122 passed | **122/122 passed (0 failed)** (`--dialect databricks --strict-column-order`) |
| GoogleSQL native differential suite (`tests/differential`) | Included in dir | 13/13 passed | **13/13 passed (0 failed)** (`--dialect googlesql`) |
| Rewritten GoogleSQL corpus equivalence | N/A | N/A | **17/17 rewritten fixtures** execute identically on DataFusion |
| Crate packaging (`cargo package --workspace`) | Missing metadata | PASS | PASS (`pipesql-core`, `pipesql-exec`, `pipesql-cli` `0.2.0`, 0 warnings) |
| Supply chain (`cargo deny`) | Missing `deny.toml` | PASS | PASS (`advisories ok, bans ok, licenses ok, sources ok`) |
| Secret scrubbing (`--verify-scrub`) | Basic | Hardened | Hardened (`0` leaks across `tests/differential`, docs, and reports) |

## 2. Changes in 0.2.0

- **AST Dialect Auto-Rewriter (`crates/pipesql-core/src/rewrite.rs`, `pipesql check --fix`, `pipesql.rewrite()`):**
  - Recursively rewrites GoogleSQL-only constructs (`|> DISTINCT` -> `|> SELECT DISTINCT *`, `|> RENAME` -> `|> EXTEND ... |> DROP ...`, `|> WINDOW` -> `|> EXTEND`, multi-branch `|> UNION/INTERSECT/EXCEPT (a), (b)` -> chained single-branch stages) across CTEs and nested subqueries.
  - Proven DataFusion result-equivalent across all 17 GoogleSQL-only fixtures in `tests/differential/databricks_live`.
- **Schema-Aware DataFusion `PIVOT` Lowering (`crates/pipesql-core/src/lower.rs`, `crates/pipesql-exec/src/lib.rs`):**
  - Added `compile_with_schemas` / `lower_query_with_schemas` and `LocalEngine::collect_registered_schemas` so `FROM tbl |> ... |> PIVOT (...)` executes without a preceding `|> SELECT` stage.
- **Multi-Statement `.sql` Script Support (`parser.rs`, `fmt.rs`, `validate.rs`, `rewrite.rs`, `pipesql-cli`, `pipesql-py`):**
  - Added `parse_script`, `format_script`, `check_script`, and `rewrite_script` wired through `pipesql check`, `pipesql check --fix`, `pipesql fmt`, and Python `check` / `format_sql` / `rewrite`.
- **Built-In Language Server (`crates/pipesql-cli/src/lsp.rs`, `pipesql lsp`):**
  - Zero-new-dependency stdio JSON-RPC LSP supporting `initialize`, `shutdown`, `exit`, `textDocument/didOpen`, `didChange`, `didClose`, `publishDiagnostics`, `formatting`, `codeAction` (Databricks quick fixes via `rewrite_script`), and `hover` (compiled SQL preview).
- **Python API Parity & Universal `abi3` Wheels (`crates/pipesql-py`):**
  - Added `pipesql.rewrite()` and `pipesql.explain()` with PEP 561 `ExplainResult` type stubs, and enabled `abi3-py39` for universal CPython 3.9+ wheel packaging.

## 3. Verification Evidence for 0.2.0

- `cargo fmt --all -- --check` & `cargo fmt --manifest-path crates/pipesql-py/Cargo.toml -- --check` -> **PASS**
- `cargo clippy --workspace --all-targets --offline -- -D warnings` & `crates/pipesql-py` clippy -> **PASS** (`0` code warnings)
- `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --offline` -> **PASS** (`0` warnings)
- `cargo deny --offline check --disable-fetch` -> **PASS** (`advisories ok, bans ok, licenses ok, sources ok`)
- `cargo test --workspace --offline` & `cargo test --workspace --doc --offline` -> **PASS** (`92` tests total: `pipesql-cli` `9`, `pipesql-core` unit `1` + snapshots `22` + lexer/parser `25` + proptests `3` + docs `4`, `pipesql-exec` unit `1` + execution `26` + docs `1`)
- `PROPTEST_CASES=512 cargo test -p pipesql-core --offline --test proptests` -> **PASS** (`3/3` passed)
- `cargo package --workspace --allow-dirty --offline --no-verify` -> **PASS** (`pipesql-core 0.2.0`, `pipesql-exec 0.2.0`, `pipesql-cli 0.2.0`)
- `cargo tree -p pipesql-core --offline` -> **PASS** (zero `tokio`, `datafusion`, `deltalake`, or `pyo3` dependencies)
- `maturin build --manifest-path crates/pipesql-py/Cargo.toml --offline` -> **PASS** (`pipesql_rs-0.2.0-cp39-abi3-macosx_11_0_arm64.whl` with `py.typed` & `__init__.pyi`)
- `pytest crates/pipesql-py/tests -v` in fresh venv -> **PASS** (`10 passed in 16.97s`)
- `cargo run --offline -q -p pipesql-cli -- diff --fixtures tests/differential/databricks_live --dialect databricks --strict-column-order --json` -> **PASS** (`total: 122, passed: 122, failed: 0`)
- `python3 scripts/capture_databricks.py --dry-run` & `--verify-scrub` across `tests/differential`, `README.md`, `crates/pipesql-py/README.md`, `CHANGELOG.md`, `SPEC.md`, `COMPATIBILITY.md`, and `.agent/LAUNCH_REPORT.md` -> **PASS** (`0` leaks)
- Non-test panic-path audit (`crates/*/src/**/*.rs` excluding comments and `#[cfg(test)]`) -> **PASS** (`0` panic paths)

## 4. Live Databricks Session & Teardown Proof (from 0.1.0 Capture Baseline)

- **Sessions run:** 1 batch capture session (`36.8s` wall-clock time) using shared SQL warehouse `explorer-wh` with `--no-stop-warehouse`.
- **Workload:** Executed 39 targeted queries in `workspace.agent_pipesql` (30+ baseline fixtures already in `tests/differential/databricks_live`); verified `22 succeeded, 17 expected PARSE_SYNTAX_ERROR (42601)`.
- **Teardown proof:** `DROP SCHEMA IF EXISTS \`workspace\`.\`agent_pipesql\` CASCADE` followed by `SHOW SCHEMAS IN workspace LIKE 'agent_pipesql'` returning `[]`. No new live warehouse calls were needed for `0.2.0`.

## 5. Product Decisions (**DECISION**)

- **Default source pipe dialect (`databricks` vs `googlesql`):** Both implemented (`PipeDialect::Databricks` default). Recommended: keep **`databricks`** as default so Databricks incompatibilities fail fast by default and can be auto-fixed via `pipesql check --fix`.
