#!/usr/bin/env python3
"""Low-cost, zero-dependency Databricks SQL Pipe Syntax live capture & scrubber.

Executes Pipe SQL corpus queries (`tests/differential/corpus/`) against a Databricks
SQL Warehouse via the Statement Execution API, scrubs all host/warehouse/token/statement/user
metadata, writes `<case>.expected.json` + `suite.meta.json` ready for `pipesql diff`,
and drops the temporary schema in `finally:`.

IMPORTANT: Does NOT stop the SQL warehouse by default so shared warehouses are safe
(`--stop-warehouse` is strictly opt-in).
"""

from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import fnmatch
import json
import os
from pathlib import Path
import re
import sys
import time
from typing import Any
import urllib.error
import urllib.request

# Inline DDL matching tests/fixtures/data/{events,agents,orders,metrics,empty_events,typed_data}.parquet row-for-row.
SEED_TABLES: dict[str, tuple[str, list[str]]] = {
    "events": (
        """
        CREATE OR REPLACE TABLE {fq_prefix}events (
            event_id BIGINT,
            agent_id STRING,
            status STRING,
            latency_ms BIGINT,
            region STRING,
            ts_epoch BIGINT
        ) USING DELTA
        """,
        [
            "(1, 'a1', 'DENY', 120, 'us-east', 1700000100)",
            "(2, 'a1', 'ALLOW', 15, 'us-east', 1700000200)",
            "(3, 'a2', 'DENY', 80, 'us-west', 1700000300)",
            "(4, 'a2', 'DENY', 200, 'us-west', 1700000400)",
            "(5, 'a3', 'ALLOW', 30, 'eu-west', 1700000500)",
            "(6, 'a1', 'DENY', 60, 'us-east', 1700000600)",
            "(7, 'a2', 'ALLOW', 25, 'us-west', 1700000700)",
            "(8, 'a3', 'DENY', 90, 'eu-west', 1700000800)",
            "(9, 'a4', 'DENY', 40, 'ap-south', 1700000900)",
            "(10, 'a1', 'ALLOW', 10, 'us-east', 1700001000)",
            "(11, 'a2', 'DENY', 150, 'us-west', 1700001100)",
            "(12, 'a3', 'ALLOW', 45, 'eu-west', 1700001200)",
        ],
    ),
    "agents": (
        """
        CREATE OR REPLACE TABLE {fq_prefix}agents (
            agent_id STRING,
            team STRING,
            tier STRING,
            active BOOLEAN
        ) USING DELTA
        """,
        [
            "('a1', 'sec', 'gold', true)",
            "('a2', 'sec', 'silver', true)",
            "('a3', 'plat', 'gold', false)",
            "('a4', 'ops', 'bronze', true)",
        ],
    ),
    "orders": (
        """
        CREATE OR REPLACE TABLE {fq_prefix}orders (
            order_id BIGINT,
            agent_id STRING,
            amount DOUBLE,
            category STRING
        ) USING DELTA
        """,
        [
            "(101, 'a1', 12.5, 'compute')",
            "(102, 'a1', 45.0, 'storage')",
            "(103, 'a2', 30.0, 'compute')",
            "(104, 'a3', 100.0, 'gpu')",
            "(105, 'a1', 22.5, 'network')",
            "(106, 'a2', 15.0, 'storage')",
            "(107, 'a4', 60.0, 'gpu')",
            "(108, 'a3', 40.0, 'compute')",
        ],
    ),
    "metrics": (
        """
        CREATE OR REPLACE TABLE {fq_prefix}metrics (
            metric_id BIGINT,
            agent_id STRING,
            score DOUBLE,
            label STRING,
            retries BIGINT,
            flagged BOOLEAN
        ) USING DELTA
        """,
        [
            "(1, 'a1', 95.5, 'high', 0, false)",
            "(2, 'a1', NULL, 'missing', 3, true)",
            "(3, 'a2', 82.0, 'mid', NULL, false)",
            "(4, 'a2', 82.0, NULL, 1, NULL)",
            "(5, 'a3', 70.25, 'low', 2, true)",
            "(6, 'a3', NULL, NULL, 0, false)",
            "(7, 'a4', 60.0, 'low', NULL, false)",
            "(8, 'a4', 91.0, 'high', 1, NULL)",
        ],
    ),
    "empty_events": (
        """
        CREATE OR REPLACE TABLE {fq_prefix}empty_events (
            event_id BIGINT,
            agent_id STRING,
            status STRING,
            latency_ms BIGINT,
            region STRING,
            ts_epoch BIGINT
        ) USING DELTA
        """,
        [],
    ),
    "typed_data": (
        """
        CREATE OR REPLACE TABLE {fq_prefix}typed_data (
            id BIGINT,
            price DECIMAL(10, 2),
            qty BIGINT,
            event_date DATE,
            event_ts TIMESTAMP
        ) USING DELTA
        """,
        [
            "(1, 10.50, 2, DATE '2026-01-01', TIMESTAMP '2026-01-01T00:00:00Z')",
            "(2, 25.00, 1, DATE '2026-01-02', TIMESTAMP '2026-01-02T01:00:00Z')",
            "(3, 5.25, 4, DATE '2026-01-03', NULL)",
            "(4, 100.00, 1, DATE '2026-01-04', TIMESTAMP '2026-01-04T01:00:00Z')",
            "(5, 7.50, 3, DATE '2026-01-05', TIMESTAMP '2026-01-05T01:00:00Z')",
        ],
    ),
}

SECRET_PATTERNS: list[tuple[str, re.Pattern[str]]] = [
    ("Databricks PAT token (dapi...)", re.compile(r"\bdapi[0-9a-fA-F]{16,}\b")),
    ("Databricks OAuth/JWT token", re.compile(r"\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9._-]{10,}\.[A-Za-z0-9._-]{10,}\b")),
    ("AWS/R2 access key ID", re.compile(r"\b(?:AKIA|ASIA|ABIA|ACCA)[0-9A-Z]{16}\b")),
    (
        "Pre-signed URL signature",
        re.compile(r"(?:X-Amz-Signature|X-Amz-Security-Token|X-Amz-Credential|[?&]sig)=[^&\s\"']+", re.IGNORECASE),
    ),
    (
        "Databricks workspace URL",
        re.compile(r"https?://[a-zA-Z0-9._-]+\.(cloud\.databricks\.com|azuredatabricks\.net|gcp\.databricks\.com)"),
    ),
    ("warehouse_id field", re.compile(r'"warehouse_id"\s*:')),
    ("statement_id field", re.compile(r'"statement_id"\s*:')),
    ("bearer token header", re.compile(r"Bearer\s+[A-Za-z0-9._-]+", re.IGNORECASE)),
    ("email address", re.compile(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b")),
]

MESSAGE_REDACTIONS: list[tuple[re.Pattern[str], str]] = [
    (re.compile(r"\bdapi[0-9a-fA-F]{8,}\b"), "<REDACTED_TOKEN>"),
    (re.compile(r"\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9._-]{10,}\.[A-Za-z0-9._-]{10,}\b"), "<REDACTED_JWT>"),
    (re.compile(r"\b(?:AKIA|ASIA|ABIA|ACCA)[0-9A-Z]{16}\b"), "<REDACTED_KEY>"),
    (
        re.compile(r"https?://[a-zA-Z0-9._-]+\.(cloud\.databricks\.com|azuredatabricks\.net|gcp\.databricks\.com)[^\s\"']*"),
        "<REDACTED_WORKSPACE_URL>",
    ),
    (re.compile(r"(?:X-Amz-Signature|X-Amz-Security-Token|X-Amz-Credential|[?&]sig)=[^&\s\"']+", re.IGNORECASE), "<REDACTED_SIG>"),
    (re.compile(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b"), "<REDACTED_EMAIL>"),
    (re.compile(r"Bearer\s+[A-Za-z0-9._-]+", re.IGNORECASE), "Bearer <REDACTED>"),
    (re.compile(r"SQLSTATE:\s*[A-Z0-9]{5}"), "SQLSTATE: <KEEP>"),
]


def scrub_error_message(message: str, known_ids: list[str] | None = None) -> str:
    """Redact workspace hosts, tokens, keys, JWTs, signed URLs, emails, and IDs from error text."""
    # Preserve SQLSTATE tokens before redacting, then apply redaction patterns cleanly.
    cleaned = message
    for pattern, repl in MESSAGE_REDACTIONS[:-1]:
        cleaned = pattern.sub(repl, cleaned)
    if known_ids:
        for secret_id in known_ids:
            if secret_id:
                cleaned = cleaned.replace(secret_id, "<REDACTED_ID>")
    # Truncate verbose multi-line stack/hint tails to keep fixtures compact and clean.
    first_lines = [line.strip() for line in cleaned.splitlines() if line.strip()]
    summary = " ".join(first_lines[:3])
    return summary[:320]


def parse_error_metadata(message: str) -> tuple[str | None, str | None]:
    """Extract error class like `[PARSE_SYNTAX_ERROR]` and `SQLSTATE: 42601` if present."""
    cls_match = re.search(r"\[([A-Z][A-Z0-9_.]+)\]", message)
    sqlstate_match = re.search(r"SQLSTATE:\s*([A-Z0-9]{5})", message)
    return (
        cls_match.group(1) if cls_match else None,
        sqlstate_match.group(1) if sqlstate_match else None,
    )


def scrub_statement_response(
    raw: dict[str, Any],
    known_ids: list[str] | None = None,
) -> dict[str, Any]:
    """Strip all workspace/warehouse/token/statement/user metadata from a Databricks API response."""
    status = raw.get("status", {}) if isinstance(raw.get("status"), dict) else {}
    state = str(status.get("state", "")).upper()

    if state in {"FAILED", "CANCELED", "CLOSED"} or ("manifest" not in raw and "error" in status):
        err = status.get("error", {}) if isinstance(status.get("error"), dict) else {}
        raw_msg = str(err.get("message", ""))
        error_class, sql_state = parse_error_metadata(raw_msg)
        scrubbed_ids = list(known_ids or [])
        for key in ("statement_id", "warehouse_id"):
            val = raw.get(key)
            if isinstance(val, str) and val:
                scrubbed_ids.append(val)

        out: dict[str, Any] = {
            "expected_error": True,
            "error_code": str(err.get("error_code", state or "EXECUTION_ERROR")),
        }
        if error_class:
            out["error_class"] = error_class
        if sql_state:
            out["sql_state"] = sql_state
        if raw_msg:
            out["message"] = scrub_error_message(raw_msg, scrubbed_ids)
        return out

    manifest_in = raw.get("manifest") or {}
    schema_in = manifest_in.get("schema") or {}
    cols_in = schema_in.get("columns") or []
    result_in = raw.get("result") or {}

    columns = [
        {
            "name": str(col.get("name", "")),
            "type_name": str(col.get("type_name", "STRING")),
        }
        for col in cols_in
    ]

    data_array = result_in.get("data_array")
    if data_array is None:
        data_array = []

    return {
        "manifest": {"schema": {"columns": columns}},
        "result": {"data_array": data_array},
    }


def scan_directory_for_leaks(target_path: Path) -> list[str]:
    """Return human-readable leak descriptions if any fixture/doc file or directory contains secrets/URLs/IDs."""
    findings: list[str] = []
    if not target_path.exists():
        return [f"path does not exist: {target_path}"]

    candidates = [target_path] if target_path.is_file() else sorted(target_path.rglob("*"))
    for path in candidates:
        if not path.is_file():
            continue
        if target_path.is_dir() and path.suffix not in {".json", ".sql", ".md", ".txt"}:
            continue
        try:
            text = path.read_text(encoding="utf-8")
        except UnicodeDecodeError:
            continue
        for label, pattern in SECRET_PATTERNS:
            if pattern.search(text):
                findings.append(f"{path}: matched {label}")
    return findings


def build_seed_statements(catalog: str | None, schema: str) -> tuple[str, list[str], str]:
    """Build deterministic CREATE SCHEMA + CREATE OR REPLACE TABLE + INSERT statements."""
    if catalog:
        fq_schema = f"`{catalog}`.`{schema}`"
        fq_prefix = f"{fq_schema}."
    else:
        fq_schema = f"`{schema}`"
        fq_prefix = f"{fq_schema}."

    stmts = [f"CREATE SCHEMA IF NOT EXISTS {fq_schema}"]
    for table_name, (ddl_tmpl, rows) in SEED_TABLES.items():
        stmts.append(ddl_tmpl.format(fq_prefix=fq_prefix).strip())
        if rows:
            values_sql = ",\n".join(rows)
            stmts.append(f"INSERT INTO {fq_prefix}{table_name} VALUES\n{values_sql}")

    cleanup_stmt = f"DROP SCHEMA IF EXISTS {fq_schema} CASCADE"
    return fq_schema, stmts, cleanup_stmt


def filter_sql_files(sql_files: list[Path], only_spec: str | None) -> list[Path]:
    """Filter corpus SQL files by comma-separated globs matching filename or stem."""
    if not only_spec:
        return sql_files
    patterns = [p.strip() for p in only_spec.split(",") if p.strip()]
    selected: list[Path] = []
    for path in sql_files:
        if any(
            fnmatch.fnmatch(path.name, pat) or fnmatch.fnmatch(path.stem, pat)
            for pat in patterns
        ):
            selected.append(path)
    return selected


class DatabricksSqlClient:
    """Minimal stdlib-only Databricks SQL Statement Execution API client."""

    def __init__(self, host: str, token: str, warehouse_id: str, timeout_s: int = 30) -> None:
        self.host = host.rstrip("/")
        if not self.host.startswith("https://") and not self.host.startswith("http://"):
            self.host = f"https://{self.host}"
        self.token = token
        self.warehouse_id = warehouse_id
        self.timeout_s = timeout_s

    def _request(self, method: str, path: str, body: dict[str, Any] | None = None) -> dict[str, Any]:
        url = f"{self.host}{path}"
        data = json.dumps(body).encode("utf-8") if body is not None else None
        headers = {
            "Authorization": f"Bearer {self.token}",
            "Content-Type": "application/json",
            "Accept": "application/json",
        }
        req = urllib.request.Request(url, data=data, headers=headers, method=method)
        try:
            with urllib.request.urlopen(req, timeout=self.timeout_s) as resp:
                raw = resp.read().decode("utf-8")
                return json.loads(raw) if raw.strip() else {}
        except urllib.error.HTTPError as exc:
            detail = exc.read().decode("utf-8", errors="replace")
            raise RuntimeError(f"HTTP {exc.code} on {path}: {scrub_error_message(detail)}") from exc

    def execute_statement(
        self,
        sql: str,
        catalog: str | None = None,
        schema: str | None = None,
    ) -> dict[str, Any]:
        payload: dict[str, Any] = {
            "warehouse_id": self.warehouse_id,
            "statement": sql,
            "wait_timeout": "30s",
            "on_wait_timeout": "CONTINUE",
            "disposition": "INLINE",
            "format": "JSON_ARRAY",
        }
        if catalog:
            payload["catalog"] = catalog
        if schema:
            payload["schema"] = schema

        resp = self._request("POST", "/api/2.0/sql/statements", payload)
        statement_id = resp.get("statement_id")
        state = str((resp.get("status") or {}).get("state", "")).upper()

        deadline = time.monotonic() + self.timeout_s
        while state in {"PENDING", "RUNNING"} and statement_id and time.monotonic() < deadline:
            time.sleep(0.5)
            resp = self._request("GET", f"/api/2.0/sql/statements/{statement_id}")
            state = str((resp.get("status") or {}).get("state", "")).upper()

        return resp

    def stop_warehouse(self) -> None:
        self._request("POST", f"/api/2.0/sql/warehouses/{self.warehouse_id}/stop", {})


def write_live_suite_meta(out_dir: Path, corpus_dir: Path) -> None:
    rel_sql_dir = os.path.relpath(corpus_dir.resolve(), out_dir.resolve())
    data_dir = corpus_dir.resolve().parents[1] / "fixtures" / "data"
    rel_data_dir = os.path.relpath(data_dir, out_dir.resolve())

    meta = {
        "sql_dir": rel_sql_dir,
        "tables": {
            name: os.path.join(rel_data_dir, f"{name}.parquet")
            for name in SEED_TABLES
        },
        "order_sensitive": True,
        "column_order_sensitive": True,
        "float_tolerance": 1e-6,
    }
    (out_dir / "suite.meta.json").write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8")


def run_dry_run(corpus_dir: Path, catalog: str | None, schema: str, only_spec: str | None) -> int:
    sql_files = filter_sql_files(sorted(corpus_dir.glob("*.sql")), only_spec)
    if not sql_files:
        print(f"error: no matching .sql files found in {corpus_dir}", file=sys.stderr)
        return 1

    fq_schema, stmts, cleanup = build_seed_statements(catalog, schema)

    # Self-test scrubber against synthetic secrets in both success and error responses.
    synthetic_token = "dapi" + "0123456789abcdef" * 2
    synthetic_ok = {
        "statement_id": "01ef0000-0000-0000-0000-000000000000",
        "warehouse_id": "abc12345def67890",
        "host": "https://dbc-deadbeef-1234.cloud.databricks.com",
        "token": synthetic_token,
        "status": {"state": "SUCCEEDED"},
        "manifest": {
            "schema": {
                "columns": [
                    {"name": "agent_id", "type_name": "STRING", "position": 0},
                    {"name": "denials", "type_name": "LONG", "position": 1},
                ]
            }
        },
        "result": {"data_array": [["a2", "3"]]},
    }
    synthetic_err = {
        "statement_id": "01ef0000-0000-0000-0000-000000000001",
        "warehouse_id": "abc12345def67890",
        "status": {
            "state": "FAILED",
            "error": {
                "error_code": "BAD_REQUEST",
                "message": (
                    "[PARSE_SYNTAX_ERROR] Syntax error at or near 'RENAME'. SQLSTATE: 42601 "
                    "host=https://dbc-deadbeef-1234.cloud.databricks.com user=alice@example.com "
                    f"token={synthetic_token} AKIAIOSFODNN7EXAMPLE "
                    "https://r2.example.com/obj?X-Amz-Signature=deadbeef"
                ),
            },
        },
    }
    for payload in (synthetic_ok, synthetic_err):
        scrubbed_text = json.dumps(
            scrub_statement_response(payload, ["abc12345def67890", "01ef0000-0000-0000-0000-000000000001"])
        )
        for label, pattern in SECRET_PATTERNS:
            if pattern.search(scrubbed_text):
                print(f"error: scrubber self-test leaked {label}", file=sys.stderr)
                return 1

    print("Dry-run OK (0 network calls)")
    print(f"  Corpus queries:   {len(sql_files)} files in {corpus_dir}")
    print(f"  Target schema:    {fq_schema}")
    print(f"  Seed statements:  {len(stmts)} ({len(SEED_TABLES)} tables: {', '.join(SEED_TABLES)})")
    print(f"  Cleanup statement:{cleanup}")
    print("  Scrubber check:   PASS (zero secrets/URLs/IDs/emails retained)")
    return 0


def run_live_capture(args: argparse.Namespace) -> int:
    host = os.environ.get("DATABRICKS_HOST", "").strip()
    token = os.environ.get("DATABRICKS_TOKEN", "").strip()
    warehouse_id = os.environ.get("DATABRICKS_WAREHOUSE_ID", "").strip()

    missing = [
        name
        for name, val in [
            ("DATABRICKS_HOST", host),
            ("DATABRICKS_TOKEN", token),
            ("DATABRICKS_WAREHOUSE_ID", warehouse_id),
        ]
        if not val
    ]
    if missing:
        print(
            f"error: missing required environment variables: {', '.join(missing)}",
            file=sys.stderr,
        )
        return 1

    corpus_dir = Path(args.corpus)
    out_dir = Path(args.out)
    sql_files = filter_sql_files(sorted(corpus_dir.glob("*.sql")), args.only)
    if not sql_files:
        print(f"error: no matching .sql files found in {corpus_dir}", file=sys.stderr)
        return 1

    out_dir.mkdir(parents=True, exist_ok=True)
    write_live_suite_meta(out_dir, corpus_dir)

    client = DatabricksSqlClient(host, token, warehouse_id, timeout_s=args.timeout)
    catalog = args.catalog.strip() or None
    fq_schema, seed_stmts, cleanup_stmt = build_seed_statements(catalog, args.schema)

    started = time.monotonic()
    succeeded = 0
    errored = 0

    try:
        print(f"Seeding {len(SEED_TABLES)} Delta tables into {fq_schema}...")
        for stmt in seed_stmts:
            resp = client.execute_statement(stmt)
            state = str((resp.get("status") or {}).get("state", "")).upper()
            if state != "SUCCEEDED":
                raise RuntimeError(f"seed statement failed ({state}): {stmt.splitlines()[0]}")

        print(f"Capturing {len(sql_files)} Pipe SQL queries (concurrency={args.concurrency})...")

        def run_one(sql_path: Path) -> tuple[str, dict[str, Any]]:
            sql = sql_path.read_text(encoding="utf-8")
            raw = client.execute_statement(sql, catalog=catalog, schema=args.schema)
            return sql_path.stem, scrub_statement_response(raw, [warehouse_id])

        with ThreadPoolExecutor(max_workers=args.concurrency) as pool:
            futures = [pool.submit(run_one, p) for p in sql_files]
            for fut in as_completed(futures):
                stem, scrubbed = fut.result()
                target = out_dir / f"{stem}.expected.json"
                target.write_text(json.dumps(scrubbed, indent=2) + "\n", encoding="utf-8")
                if scrubbed.get("expected_error"):
                    errored += 1
                else:
                    succeeded += 1
    finally:
        if not args.keep_schema:
            try:
                client.execute_statement(cleanup_stmt)
                print(f"Dropped temporary schema {fq_schema}.")
            except Exception as exc:
                print(f"warning: failed to drop schema {fq_schema}: {exc}", file=sys.stderr)

        if args.stop_warehouse and not args.no_stop_warehouse:
            try:
                client.stop_warehouse()
                print("Stopped SQL warehouse (--stop-warehouse requested).")
            except Exception as exc:
                print(f"warning: failed to stop warehouse: {exc}", file=sys.stderr)

    leaks = scan_directory_for_leaks(out_dir)
    if leaks:
        print("ERROR: scrub verification detected potential leaks:", file=sys.stderr)
        for item in leaks:
            print(f"  {item}", file=sys.stderr)
        return 1

    elapsed = time.monotonic() - started
    print(
        f"Captured {succeeded + errored} fixtures ({succeeded} succeeded, {errored} error cases) "
        f"in {elapsed:.1f}s -> {out_dir}"
    )
    print(f"Next: pipesql diff --fixtures {out_dir} --dialect databricks --strict-column-order")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Capture and scrub Databricks SQL Pipe Syntax differential fixtures."
    )
    parser.add_argument("--corpus", default="tests/differential/corpus", help="Input .sql corpus directory")
    parser.add_argument("--out", default="tests/differential/databricks_live", help="Output directory for scrubbed .expected.json")
    parser.add_argument("--catalog", default=os.environ.get("DATABRICKS_CATALOG", ""), help="Optional Unity Catalog name")
    parser.add_argument("--schema", default="pipesql_capture_tmp", help="Temporary schema name for seeded tables")
    parser.add_argument("--only", default=None, help="Comma-separated globs to capture a subset of corpus files")
    parser.add_argument("--concurrency", type=int, default=8, help="Parallel Statement Execution API calls")
    parser.add_argument("--timeout", type=int, default=30, help="Per-statement timeout in seconds")
    parser.add_argument("--dry-run", action="store_true", help="Validate corpus, DDL, and scrubber offline (zero network calls)")
    parser.add_argument("--verify-scrub", type=Path, help="Scan a directory for leaked Databricks tokens/URLs/IDs/keys/emails")
    parser.add_argument("--keep-schema", action="store_true", help="Do not drop temporary schema after capture")
    parser.add_argument("--stop-warehouse", action="store_true", help="Opt-in: stop SQL warehouse after capture (unsafe on shared warehouses)")
    parser.add_argument("--no-stop-warehouse", action="store_true", help="Explicitly keep warehouse running after capture (default)")

    args = parser.parse_args(argv)

    if args.verify_scrub is not None:
        findings = scan_directory_for_leaks(args.verify_scrub)
        if findings:
            for item in findings:
                print(f"LEAK: {item}", file=sys.stderr)
            return 1
        print(f"Scrub verification passed: 0 leaks in {args.verify_scrub}")
        return 0

    if args.dry_run:
        return run_dry_run(Path(args.corpus), args.catalog.strip() or None, args.schema, args.only)

    return run_live_capture(args)


if __name__ == "__main__":
    raise SystemExit(main())
