from typing import Any, Literal, TypedDict

TargetDialect = Literal["datafusion", "duckdb", "ansi"]
PipeDialect = Literal["databricks", "googlesql"]


class ExplainResult(TypedDict):
    stage_count: int
    stages: list[str]
    compiled_sql: str
    logical_plan: str | None
    physical_plan: str | None


def check(sql: str, dialect: PipeDialect = "databricks") -> None:
    """Validate Pipe SQL syntax and dialect compatibility without lowering."""
    ...

def rewrite(sql: str, dialect: PipeDialect = "databricks") -> str:
    """Rewrite GoogleSQL-only constructs (`DISTINCT`, `RENAME`, `WINDOW`, multi-branch set ops) into dialect-compatible Pipe SQL."""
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
    """Format a Pipe SQL query or multi-statement script deterministically while preserving comments."""
    ...

def explain(
    sql: str,
    tables: dict[str, str] | None = None,
    dialect: PipeDialect = "databricks",
) -> ExplainResult:
    """Inspect compiled DataFusion SQL, pipeline stages, and optional logical/physical query plans."""
    ...

def run(
    sql: str,
    tables: dict[str, str],
    dialect: PipeDialect = "databricks",
) -> list[dict[str, Any]]:
    """Execute a Pipe SQL query locally over named Parquet, CSV, JSON, or Delta Lake tables."""
    ...
