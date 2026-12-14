# Contributing to `pipesql-rs`

Thank you for your interest in contributing to `pipesql-rs`!

## Architecture & Code Standards

1. **Keep `pipesql-core` pure:** `pipesql-core` must remain completely free of `tokio`, `datafusion`, `deltalake`, and `pyo3` dependencies so downstream tools can embed the compiler with minimal compile times.
2. **Real compiler passes:** Implement features through the lexer, recursive-descent parser, typed AST, validator, formatter, and structured lowering passes—never via regex or string replacement.
3. **Preserve spans and errors:** Every token and AST node carries byte + line/column spans. Surface syntax, validation, and lowering errors through `miette` diagnostics and typed `thiserror` `Result` values.
4. **No panics in library code:** Never use `unwrap()`, `expect()`, `todo!()`, or `unimplemented!()` on input-driven paths outside `#[cfg(test)]`.
5. **100% offline test suite:** All `cargo test` and `pytest` runs must pass completely offline without network calls.

## Development Setup

### Prerequisites
- Rust `1.95` or newer (with `rustfmt` and `clippy`).
  > **macOS note:** If Homebrew `rustc` is on your `PATH`, prepend rustup first: `export PATH="$HOME/.cargo/bin:$PATH"`.
- Python `>=3.9`, `maturin`, and `pytest` (if working on `crates/pipesql-py`).

### Local Verification Commands

```bash
# Format, lint, test, and build docs offline
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --workspace --doc
cargo doc --workspace --no-deps

# Verify the offline 122-query Databricks differential suite
cargo run -p pipesql-cli -- diff --fixtures tests/differential/databricks_live --dialect databricks --strict-column-order

# Verify Python bindings in a clean virtualenv
maturin develop --manifest-path crates/pipesql-py/Cargo.toml
pytest crates/pipesql-py/tests -v
```

## Adding Pipe Operators or Differential Fixtures

1. Add syntax, AST, parser, validator, formatter, and lowering coverage in `crates/pipesql-core`, including snapshot and `proptest` coverage.
2. Add or update differential fixtures in `tests/differential/corpus/` (plus optional `.meta.json` for `order_sensitive: false` cases) and add execution tests in `crates/pipesql-exec`.
3. Never commit raw cloud responses, tokens, hostnames, emails, or warehouse/statement IDs. Always run:

```bash
python3 scripts/capture_databricks.py --dry-run
python3 scripts/capture_databricks.py --verify-scrub tests/differential
python3 scripts/capture_databricks.py --verify-scrub COMPATIBILITY.md
```

See [DATABRICKS_CAPTURE.md](DATABRICKS_CAPTURE.md) for safe live capture instructions.
