## Summary
Describe the change and why it's needed.

## Checklist
- [ ] `pipesql-core` remains free of `tokio`, `datafusion`, `deltalake`, and `pyo3` dependencies
- [ ] `cargo fmt --all -- --check` passes (and `crates/pipesql-py` if modified)
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes
- [ ] `cargo test --workspace` and `cargo test --workspace --doc` pass 100% offline
- [ ] Zero secrets/tokens/workspace URLs introduced (`python3 scripts/capture_databricks.py --verify-scrub ...`)
