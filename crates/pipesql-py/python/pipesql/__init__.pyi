from typing import Any, Literal

TargetDialect = Literal["datafusion", "duckdb", "ansi"]
PipeDialect = Literal["databricks", "googlesql"]

def check(sql: str, dialect: PipeDialect = "databricks") -> None:
    """Validate Pipe SQL syntax and dialect compatibility without lowering."""
    ...

def compile(
    sql: str,
    dialect: TargetDialect = "datafusion",
    pretty: bool = True,
    pipe_dialect: PipeDialect = "databricks",
) -> str:
    """Compile a Pipe SQL query into standard SQL for the target dialect."""
    ...

def format_sql(sql: str) -> str:
    """Format a Pipe SQL query deterministically while preserving comments."""
    ...

def run(
    sql: str,
    tables: dict[str, str],
    dialect: PipeDialect = "databricks",
) -> list[dict[str, Any]]:
    """Execute a Pipe SQL query locally over named Parquet, CSV, JSON, or Delta Lake tables."""
    ...
