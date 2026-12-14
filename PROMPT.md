Read `AGENTS.md`, `SPEC.md`, and all files under `.agent/rules/` before modifying code.

Execute **Milestone 1** for `pipesql-rs` completely offline ($0 cloud spend): a native Rust compiler, DataFusion query runner, CLI, and Python (`PyO3`) library for Databricks SQL and GoogleSQL Pipe Syntax (`|>`).

### Execution Steps
1. **Plan first:** Produce a tight Implementation Plan artifact mapping the lexer tokens, AST nodes, dialect lowering rules (`datafusion`, `duckdb`, `ansi`), and DataFusion execution test plan.
2. **Verify dependencies:** Add compatible `datafusion` and `deltalake` crates to `crates/pipesql-exec/Cargo.toml` and confirm `cargo check --workspace` compiles cleanly. Keep `pipesql-core` completely free of `tokio`, `datafusion`, and `pyo3`.
3. **Implement `pipesql-core`:**
   - Hand-written spanned lexer and recursive-descent parser (zero regex rewriting).
   - Full operator coverage: leading `FROM`, `|> WHERE`, `|> SELECT`, `|> EXTEND`, `|> SET`, `|> DROP`, `|> RENAME`, `|> AS`, `|> AGGREGATE ... [GROUP BY ...]`, `|> ORDER BY`, `|> LIMIT/OFFSET`, `|> DISTINCT`, `|> JOIN`, `|> UNION/INTERSECT/EXCEPT`, `|> WINDOW`, `|> TABLESAMPLE`, and `|> CALL`, plus CTEs and nested pipe subqueries.
   - Crisp `miette` diagnostics with source spans and lossless formatter (`pipesql fmt`).
   - Multi-dialect lowering for `datafusion`, `duckdb`, and `ansi`.
4. **Implement `pipesql-exec` & `pipesql-cli`:**
   - Execute compiled pipe SQL over local Parquet and Delta tables via DataFusion.
   - Wire `pipesql compile`, `pipesql run`, `pipesql fmt`, `pipesql explain`, and `pipesql diff --fixtures tests/differential/`.
5. **Implement `pipesql-py`:** Expose `compile(sql, dialect="datafusion", pretty=True)` and `run(sql, tables)` cleanly under `crates/pipesql-py`.
6. **Test & Verify:**
   - Ship at least 60 automated tests (lexer/parser/diagnostics, dialect snapshots, DataFusion execution tests on local Parquet + Delta fixtures, and seeded differential fixtures under `tests/differential/`).
   - Update `README.md` with concrete CLI usage, a 5-line pipe example, and supported operator matrix.
   - Run `/verify` and `/milestone-1-check`. Fix every warning and clippy lint, then output a Walkthrough artifact with real `cargo test --workspace` output.
