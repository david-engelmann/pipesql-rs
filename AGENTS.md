# AGENTS.md — pipesql-rs

`pipesql-rs` is a native Rust compiler, Apache DataFusion local query runner, CLI, and Python (`PyO3`) library for Databricks SQL and GoogleSQL Pipe Syntax (`|>`).

## Workspace Layout
- `crates/pipesql-core`: Zero-async lexer, parser, typed AST, formatter, `miette` diagnostics, and multi-dialect SQL lowering (`ansi`, `datafusion`, `duckdb`).
- `crates/pipesql-exec`: Embedded Apache DataFusion execution engine reading local Parquet and Delta Lake (`delta-rs`) tables.
- `crates/pipesql-cli`: `pipesql` binary (`compile`, `run`, `fmt`, `explain`, `diff`).
- `crates/pipesql-py`: `PyO3` + `maturin` bindings exposing `compile()` and `run()`.

## Workflow
1. Read `PROMPT.md` and `SPEC.md`.
2. Verify dependencies so `cargo check --workspace` succeeds before deep coding.
3. Build `pipesql-core` first with exhaustive unit + snapshot tests, then `pipesql-exec`, `pipesql-cli`, and `pipesql-py`.
4. Run `/verify` before finishing any milestone.
