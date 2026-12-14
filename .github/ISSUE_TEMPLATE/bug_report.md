---
name: Bug report
about: Report a parser, dialect validation, lowering, execution, or CLI/Python bug
title: "[bug]: "
labels: ["bug"]
---

> **Security reminder:** Please do not paste Databricks workspace URLs, API tokens, warehouse IDs, or private data into GitHub issues.

## Description
A concise summary of what went wrong.

## Reproduction Input
```sql
FROM events
|> WHERE status = 'DENY'
```

- **Command / API call:** (e.g. `pipesql check --dialect databricks ...`, `pipesql.compile(...)`)
- **Target dialect (if compiling):** `datafusion` | `duckdb` | `ansi`
- **Source dialect:** `databricks` | `googlesql`
- **Version:** output of `pipesql --version` or Python package version

## Expected vs. Actual Behavior
What did you expect to happen, and what happened instead?
