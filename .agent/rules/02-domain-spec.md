---
trigger: model_decision
description: Apply when implementing SQL Pipe Syntax grammar, operator semantics, or dialect lowering
---
# SQL Pipe Syntax Semantics Reference

Follow the GoogleSQL VLDB 2024 Pipe Syntax paper and Databricks SQL Pipe Syntax specification:

- **Entry point:** Queries may begin directly with `FROM <table_or_subquery>` (without a leading `SELECT`) or with a standard `SELECT` / `WITH` CTE query, followed by zero or more `|> <operator>` stages.
- **Core operators:** `WHERE`, `SELECT`, `EXTEND`, `SET`, `DROP`, `RENAME`, `AS`, `AGGREGATE ... [GROUP BY ...]`, `ORDER BY`, `LIMIT / OFFSET`, `DISTINCT`, `JOIN`, `UNION / INTERSECT / EXCEPT`, `WINDOW`, `TABLESAMPLE`, `CALL`.
- **Dialect lowering:**
  - `datafusion`: DataFusion supports `EXCLUDE`, CTE chaining, and subquery wrapping. Lower `SET` cleanly via CTE + `EXCLUDE` + aliased replacement or schema-aware projection.
  - `duckdb`: Supports `SELECT * EXCLUDE (...) REPLACE (...)`.
  - `ansi`: Portable CTE chain (`WITH __pipe_0 AS (...), __pipe_1 AS (...) SELECT * FROM __pipe_n`).
- **Chaining rule:** Each pipe stage transforms the output table of the previous stage left-to-right. Nested pipe queries inside `EXISTS`, `IN`, CTEs, or `JOIN (...)` parse and lower recursively.
