# Launch Readiness Report — `pipesql-rs` 0.2.2

**Final Verdict:** **Ready** (all `v0.1.0`–`v0.2.2` capabilities verified offline; `pyo3 0.30.1` resolves all 3 Dependabot security alerts; CodeQL Default setup enabled across Actions, Python, and Rust)

## 1. Version Comparison

| Metric | Baseline (Pre-Run) | `0.1.0` | `0.2.0` | `0.2.1` |
|---|---|---|---|---|
| Format check (`cargo fmt`) | PASS | PASS | PASS | PASS (`crates` + `crates/pipesql-py`) |
| Clippy (`-D warnings`) | PASS | PASS | PASS | PASS (`0` warnings, `0` manifest warnings) |
| Rust workspace + doc tests | 79 tests | 86 tests | 92 tests | **92 tests** (`87` unit/int/proptest + `5` doc-tests), `0` failed |
| Python bindings (`maturin` + `pytest`) | Not in CI | 9/9 (`cp312`) | 10/10 (`cp39-abi3`) | **10/10 (`cp39-abi3` wheel)** |
| Rustdoc (`-D warnings`) | PASS | PASS | PASS | PASS (`0` warnings) |
| Databricks live conformance | 83/100 | 122/122 | 122/122 | **122/122 passed (`0` failed)** |
| Rewritten GoogleSQL corpus equivalence | N/A | N/A | 17/17 | **17/17 identical on DataFusion** |
| Crate packaging (`cargo package --workspace`) | Missing metadata | PASS | PASS | PASS (`0` warnings, distinct `homepage`/`documentation`/`repository`) |
| Supply chain (`cargo deny`) | Missing `deny.toml` | PASS (3 targets) | PASS (3 targets) | **PASS across 5 targets** (incl. Linux ARM64 & Windows x64) |
| Workflow lint (`actionlint`) | N/A | PASS | PASS | PASS (`0` issues) |
| Secret scrubbing (`--verify-scrub`) | Basic | Hardened | Hardened | **0 leaks** across `tests/differential` and all docs |
| Cross-platform release matrix | None | Linux x64, macOS arm64/x64 | Linux x64, macOS arm64/x64 | **+ Linux ARM64 & Windows x64** (CLI + `cp39-abi3` wheels) |

## 2. Changes in 0.2.1

- **LSP Polish (`crates/pipesql-cli/src/lsp.rs`, `tests/cli_tests.rs`):**
  - Added dialect-aware `textDocument/completion` (`>` and space triggers) excluding GoogleSQL-only operators under `databricks`.
  - Upgraded `textDocument/hover` to parse, validate, and preview multi-statement `;`-separated `.sql` scripts.
- **Windows Delta Lake Compatibility (`crates/pipesql-exec/src/lib.rs`):**
  - Stripped Windows `\\?\` verbatim extended-length prefix before `Url::from_directory_path`.
- **Metadata, Security & CI/Release Automation:**
  - Added `homepage = "https://github.com/david-engelmann/pipesql-rs#readme"` across all crates and pointed `pipesql-cli` `documentation` to `SPEC.md` (zero `cargo::redundant_homepage` warnings; fixes docs.rs "not a library" link on crates.io).
  - Converted all relative repository file links in `README.md` to absolute GitHub URLs so links work on crates.io too, and added **Editor Setup (`pipesql lsp`)** snippets (Neovim, Helix, Zed, VS Code).
  - Added `Documentation`, OS classifiers, Python `3.9`–`3.13`, and `Typing :: Typed` classifiers to `crates/pipesql-py/pyproject.toml`.
  - Added `.github/dependabot.yml` (weekly updates for workspace Cargo, `pipesql-py` Cargo, and GitHub Actions) and `pipesql-fix` to `.pre-commit-hooks.yaml`.
  - Expanded `.github/workflows/ci.yml` (`windows-latest` + extended `--verify-scrub`), `.github/workflows/release.yml` (Linux ARM64 & Windows x64 CLI/wheels + automated `CHANGELOG.md` release notes), and `deny.toml` (5 targets).
- **GitHub UI & Security Settings:**
  - Private vulnerability reporting, Dependabot alerts, Dependabot security updates, Discussions, custom 1280×640 social preview card, and safe `Protect main` ruleset configured via browser automation.

## 3. Verification Evidence (`0.2.1`)

- `actionlint .github/workflows/ci.yml .github/workflows/release.yml` -> **PASS** (`0` issues)
- `cargo fmt --all -- --check` & `crates/pipesql-py` fmt -> **PASS**
- `cargo clippy --workspace --all-targets --offline -- -D warnings` & `pipesql-py` clippy -> **PASS** (`0` warnings)
- `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --offline` -> **PASS** (`0` warnings)
- `cargo deny --offline check --disable-fetch` -> **PASS** across 5 targets (`advisories ok, bans ok, licenses ok, sources ok`)
- `cargo test --workspace --offline` & `--doc --offline` -> **PASS** (`92` tests: `pipesql-cli` `9`, `pipesql-core` `51` + `4` doc, `pipesql-exec` `27` + `1` doc)
- `cargo package --workspace --allow-dirty --offline --no-verify` -> **PASS** (`pipesql-core`, `pipesql-exec`, `pipesql-cli` `0.2.1`, `0` manifest warnings)
- `cargo run --offline -q -p pipesql-cli -- diff --fixtures tests/differential/databricks_live --dialect databricks --strict-column-order --json` -> **PASS** (`122/122` passed, `0` failed)
- `python3 scripts/capture_databricks.py --dry-run` & `--verify-scrub` -> **PASS** (`0` leaks across `tests/differential`, `README.md`, `crates/pipesql-py/README.md`, `CHANGELOG.md`, `SPEC.md`, `COMPATIBILITY.md`, `.agent/LAUNCH_REPORT.md`)
- Non-test panic-path audit -> **PASS** (`0` hits)

## 4. 0.2.2 Security & Dependency Polish

- Upgraded `pyo3` from `0.23.5` to `0.30.1` (`crates/pipesql-py/Cargo.toml`, migrated `py.allow_threads` -> `py.detach` in `crates/pipesql-py/src/lib.rs`), resolving all 3 Dependabot security alerts (`GHSA-36hh-v3qg-5jq4`, `GHSA-chgr-c6px-7xpp`, `GHSA-pph8-gcv7-4qj5`).
- Updated `tokio` to `1.55.0` across workspace and `crates/pipesql-py`.
- Upgraded GitHub Actions (`checkout@v7`, `setup-python@v7`, `upload-artifact@v7`, `download-artifact@v8`) and pinned `dtolnay/rust-toolchain` in `.github/dependabot.yml`.
- Verified `maturin build` (`cp39-abi3`) + `pytest` (`10 passed in 2.95s`), `cargo test --workspace` + `--doc` (`92` passed), `cargo deny` (`5` targets), `actionlint` (`0` issues), and `cargo package --workspace` (`0` warnings).

## 5. Product Decisions (**DECISION**)

- **Default source pipe dialect (`databricks` vs `googlesql`):** Both implemented; default remains **`databricks`** so incompatibilities fail fast and can be auto-fixed via `pipesql check --fix`, `pipesql.rewrite()`, or LSP quick fixes.
