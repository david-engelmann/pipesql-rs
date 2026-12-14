# Technical Specification — `pipesql-rs`

## Pipeline
`Pipe SQL Source` -> `pipesql-core::lexer` -> `pipesql-core::parser` (single query or `;`-separated script) -> `Typed Pipe AST` -> `pipesql-core::validate (databricks | googlesql)` / `pipesql-core::rewrite` -> `pipesql-core::fmt` / `pipesql-core::lower (datafusion | duckdb | ansi; optional schema context)` -> `pipesql-exec (DataFusion + delta-rs)` -> `pipesql-cli` (`CLI` + `pipesql lsp`)

## CLI Contract (`pipesql`)
- `pipesql check [--dialect databricks|googlesql] [--fix] [-e SQL | FILES... | -]`
- `pipesql compile --dialect <datafusion|duckdb|ansi> [--pipe-dialect databricks|googlesql] [--compact] [FILE | -e SQL]`
- `pipesql run --table name=path/to/data.parquet [--dialect databricks|googlesql] [FILE | -e SQL] --format <table|json|csv>`
- `pipesql fmt [--check] [--stdout] [FILES... | -]`
- `pipesql explain [--table name=path/to/data.parquet] [--dialect databricks|googlesql] [FILE | -e SQL]`
- `pipesql diff --fixtures tests/differential/databricks_live [--dialect databricks|googlesql] [--json] [--strict-column-order] [--strict-types] [--markdown-report PATH]`
- `pipesql lsp [--dialect databricks|googlesql]`

### Exit Codes
- `0`: Success
- `1`: Syntax, dialect validation, `fmt --check`, or `diff` verification failure
- `2`: Invalid CLI arguments, usage error, or file/I/O error

## Python API (`pipesql`)
- `pipesql.check(sql, dialect="databricks")`
- `pipesql.rewrite(sql, dialect="databricks")`
- `pipesql.compile(sql, dialect="datafusion", pretty=True, pipe_dialect="databricks")`
- `pipesql.format_sql(sql)`
- `pipesql.explain(sql, tables=None, dialect="databricks")`
- `pipesql.run(sql, tables, dialect="databricks")`
