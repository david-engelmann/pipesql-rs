from pathlib import Path
import pytest

import pipesql

ROOT = Path(__file__).resolve().parents[3]
DATA_DIR = ROOT / "tests" / "fixtures" / "data"


def test_compile_all_dialects_and_compact() -> None:
    query = "FROM events |> WHERE status = 'DENY' |> DROP ts_epoch"
    df_sql = pipesql.compile(query, dialect="datafusion", pretty=True)
    assert "SELECT * EXCLUDE (ts_epoch)" in df_sql

    duck_sql = pipesql.compile(
        "FROM events |> RENAME latency_ms AS lat_ms",
        dialect="duckdb",
        pipe_dialect="googlesql",
    )
    assert "SELECT * RENAME (latency_ms AS lat_ms)" in duck_sql

    ansi_sql = pipesql.compile(query, dialect="ansi", pretty=False)
    assert "\n" not in ansi_sql
    assert "SELECT * EXCEPT (ts_epoch)" in ansi_sql


def test_dialect_validation_check_and_compile_errors() -> None:
    pipesql.check("FROM events |> SELECT DISTINCT status", dialect="databricks")

    with pytest.raises(ValueError, match="databricks"):
        pipesql.check("FROM events |> RENAME a AS b", dialect="databricks")

    with pytest.raises(ValueError, match="databricks"):
        pipesql.compile("FROM events |> WINDOW ROW_NUMBER() OVER (ORDER BY id) AS rn")

    pipesql.check("FROM events |> RENAME a AS b", dialect="googlesql")

    with pytest.raises(ValueError):
        pipesql.compile("FROM events", dialect="postgres")
    with pytest.raises(ValueError):
        pipesql.compile("FROM events |> FILTER x = 1")


def test_format_sql_idempotent() -> None:
    raw = "from events |> where status = 'DENY' |> limit 5"
    formatted = pipesql.format_sql(raw)
    assert formatted == "FROM events\n|> WHERE status = 'DENY'\n|> LIMIT 5\n"
    assert pipesql.format_sql(formatted) == formatted


def test_run_parquet_pipeline_databricks_and_googlesql() -> None:
    rows = pipesql.run(
        """
        FROM events
        |> WHERE status = 'DENY' AND latency_ms > 50
        |> AGGREGATE COUNT(*) AS denials GROUP BY agent_id
        |> ORDER BY denials DESC
        """,
        {"events": str(DATA_DIR / "events.parquet")},
    )
    assert rows == [
        {"agent_id": "a2", "denials": 3},
        {"agent_id": "a1", "denials": 2},
        {"agent_id": "a3", "denials": 1},
    ]

    gsql_rows = pipesql.run(
        "FROM events |> SELECT region |> DISTINCT |> ORDER BY region ASC",
        {"events": str(DATA_DIR / "events.parquet")},
        dialect="googlesql",
    )
    assert len(gsql_rows) == 4


def test_run_delta_lake_join_parquet() -> None:
    rows = pipesql.run(
        """
        FROM events_delta
        |> AS d
        |> WHERE d.status = 'DENY'
        |> JOIN agents AS a ON d.agent_id = a.agent_id
        |> AGGREGATE COUNT(*) AS denials GROUP BY a.team
        |> ORDER BY denials DESC, team ASC
        """,
        {
            "events_delta": str(DATA_DIR / "events_delta"),
            "agents": str(DATA_DIR / "agents.parquet"),
        },
    )
    assert rows == [
        {"team": "sec", "denials": 5},
        {"team": "ops", "denials": 1},
        {"team": "plat", "denials": 1},
    ]
