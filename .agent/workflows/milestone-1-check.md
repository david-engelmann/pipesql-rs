---
description: Audit Milestone 1 readiness before wrapping up pipesql-rs
---
Verify every Milestone 1 gate before producing the final Walkthrough artifact:

- [ ] Hand-written lexer and recursive-descent parser handle all core pipe operators with accurate spans
- [ ] Lowered SQL executes cleanly in DataFusion and compiles cleanly for ANSI and DuckDB dialects
- [ ] At least 60 automated SQL test cases pass offline including CTEs, subqueries, AS aliasing, SET/EXTEND shadowing, and JOINs
- [ ] CLI subcommands `compile`, `run`, `fmt`, `explain`, and `diff` work end-to-end on local Parquet and Delta fixtures
- [ ] PyO3 bindings expose `compile()` and `run()` cleanly
- [ ] Differential harness `tests/differential/` passes against seeded expected fixtures

Run `/verify` and confirm zero warnings, zero skipped core tests, and zero network calls required for `cargo test --workspace`.
