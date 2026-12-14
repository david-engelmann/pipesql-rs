---
trigger: model_decision
description: Apply when writing tests, fixtures, or the Databricks SQL differential verification harness
---
# Testing & Differential Verification Rules

- Maintain both snapshot tests (pipe SQL -> lowered SQL per dialect) and execution tests (pipe SQL -> DataFusion execution over local Parquet/Delta fixtures -> exact row/schema assertions).
- For `tests/differential/`, normalize column ordering, floating-point tolerances, and null representations deterministically so live Databricks SQL Statement Execution API JSON/Parquet outputs drop in unchanged.
- Never commit Databricks tokens, workspace URLs, or warehouse IDs in fixtures.
