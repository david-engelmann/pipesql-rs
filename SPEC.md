# Technical Specification — `pipesql-rs`

## Pipeline
`Pipe SQL Source` -> `pipesql-core::lexer` -> `pipesql-core::parser` -> `Typed Pipe AST` -> `pipesql-core::validate (databricks | googlesql)` -> `pipesql-core::fmt` / `pipesql-core::lower (datafusion | duckdb | ansi)` -> `pipesql-exec (DataFusion + delta-rs)`

## CLI Contract (`pipesql`)
- `pipesql check [--dialect databricks|googlesql] [-e SQL | FILES... | -]`
- `pipesql compile --dialect <datafusion|duckdb|ansi> [--pipe-dialect databricks|googlesql] [--compact] [FILE | -e SQL]`
- `pipesql run --table name=path/to/data.parquet [--dialect databricks|googlesql] [FILE | -e SQL] --format <table|json|csv>`
- `pipesql fmt [--check] [--stdout] [FILES... | -]`
- `pipesql explain [--table name=path/to/data.parquet] [--dialect databricks|googlesql] [FILE | -e SQL]`
- `pipesql diff --fixtures tests/differential/databricks_live [--dialect databricks|googlesql] [--json] [--strict-column-order] [--strict-types] [--markdown-report PATH]`

### Exit Codes
- `0`: Success
- `1`: Syntax, dialect validation, `fmt --check`, or `diff` verification failure
- `2`: Invalid CLI arguments, usage error, or file/I/O error

## Python API (`pipesql`)
- `pipesql.check(sql, dialect="databricks")`
- `pipesql.compile(sql, dialect="datafusion", pretty=True, pipe_dialect="databricks")`
- `pipesql.format_sql(sql)`
- `pipesql.run(sql, tables, dialect="databricks")`
