import importlib.util
from pathlib import Path
import tempfile
import unittest

import pipesql

ROOT = Path(__file__).resolve().parents[3]
SCRIPT_PATH = ROOT / "scripts" / "capture_databricks.py"
CORPUS_DIR = ROOT / "tests" / "differential" / "corpus"
DATA_DIR = ROOT / "tests" / "fixtures" / "data"

SPEC = importlib.util.spec_from_file_location("capture_databricks", SCRIPT_PATH)
assert SPEC is not None and SPEC.loader is not None
capture = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(capture)


class TestCaptureDatabricksScript(unittest.TestCase):
    def test_dry_run_offline_passes(self) -> None:
        rc = capture.main(["--dry-run", "--corpus", str(CORPUS_DIR)])
        self.assertEqual(rc, 0)

    def test_scrubber_strips_all_sensitive_fields_and_preserves_error_class(self) -> None:
        fake_token = "dapi" + "0123456789abcdef" * 2
        raw_ok = {
            "statement_id": "01ef-abcd",
            "warehouse_id": "wh_12345",
            "host": "https://dbc-1234.cloud.databricks.com",
            "token": fake_token,
            "status": {"state": "SUCCEEDED"},
            "manifest": {
                "schema": {
                    "columns": [
                        {"name": "event_id", "type_name": "LONG", "position": 0},
                        {"name": "status", "type_name": "STRING", "position": 1},
                    ]
                }
            },
            "result": {"data_array": [["1", "DENY"]], "row_count": 1},
        }
        scrubbed_ok = capture.scrub_statement_response(raw_ok)
        self.assertEqual(
            scrubbed_ok,
            {
                "manifest": {
                    "schema": {
                        "columns": [
                            {"name": "event_id", "type_name": "LONG"},
                            {"name": "status", "type_name": "STRING"},
                        ]
                    }
                },
                "result": {"data_array": [["1", "DENY"]]},
            },
        )

        # Plant every secret shape into an error message and verify complete redaction.
        raw_err = {
            "statement_id": "01ef-9999",
            "warehouse_id": "wh_example_0000",
            "status": {
                "state": "FAILED",
                "error": {
                    "error_code": "BAD_REQUEST",
                    "message": (
                        "[PARSE_SYNTAX_ERROR] Syntax error near 'RENAME'. SQLSTATE: 42601 "
                        "host=https://dbc-example-0000.cloud.databricks.com "
                        f"token={fake_token} "
                        "jwt=eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTYifQ.signature123456 "
                        "key=AKIAIOSFODNN7EXAMPLE "
                        "url=https://bucket.r2.cloudflarestorage.com/a?X-Amz-Signature=deadbeef1234 "
                        "user=alice@example.com wh=wh_example_0000"
                    ),
                },
            },
        }
        scrubbed_err = capture.scrub_statement_response(raw_err, ["wh_example_0000"])
        self.assertTrue(scrubbed_err["expected_error"])
        self.assertEqual(scrubbed_err["error_code"], "BAD_REQUEST")
        self.assertEqual(scrubbed_err["error_class"], "PARSE_SYNTAX_ERROR")
        self.assertEqual(scrubbed_err["sql_state"], "42601")
        msg = scrubbed_err["message"]
        for leaked in [
            "dapi012345",
            "eyJhbGciOi",
            "AKIAIOSFODNN7EXAMPLE",
            "X-Amz-Signature",
            "alice@example.com",
            "cloud.databricks.com",
            "wh_example_0000",
            "01ef-9999",
        ]:
            self.assertNotIn(leaked, msg)

    def test_verify_scrub_catches_all_secret_shapes_and_passes_clean_dir(self) -> None:
        fake_token = "dapi" + "0123456789abcdef" * 2
        planted_payloads = [
            f'{{"token": "{fake_token}"}}',
            '{"jwt": "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTYifQ.signature123456"}',
            '{"aws": "AKIAIOSFODNN7EXAMPLE"}',
            '{"url": "https://example.com/file?X-Amz-Signature=deadbeef"}',
            '{"host": "https://dbc-1234.cloud.databricks.com"}',
            '{"email": "user@example.com"}',
            '{"warehouse_id": "12345"}',
            '{"statement_id": "67890"}',
        ]
        for payload in planted_payloads:
            with tempfile.TemporaryDirectory() as tmp:
                p = Path(tmp) / "leak.expected.json"
                p.write_text(payload)
                self.assertEqual(
                    capture.main(["--verify-scrub", tmp]),
                    1,
                    f"expected leak detector to catch: {payload}",
                )

        with tempfile.TemporaryDirectory() as clean_tmp:
            p = Path(clean_tmp) / "clean.expected.json"
            p.write_text('{"manifest": {"schema": {"columns": []}}, "result": {"data_array": []}}')
            self.assertEqual(capture.main(["--verify-scrub", clean_tmp]), 0)
            md = Path(clean_tmp) / "COMPATIBILITY.md"
            md.write_text("# Clean Report\n\nNo secrets here.\n")
            self.assertEqual(capture.main(["--verify-scrub", str(md)]), 0)
            md.write_text("Leaked host https://dbc-1234.cloud.databricks.com\n")
            self.assertEqual(capture.main(["--verify-scrub", str(md)]), 1)

    def test_inline_ddl_row_counts_match_parquet_fixtures(self) -> None:
        for table_name, (_, rows) in capture.SEED_TABLES.items():
            res = pipesql.run(
                f"FROM {table_name} |> AGGREGATE COUNT(*) AS cnt",
                {table_name: str(DATA_DIR / f"{table_name}.parquet")},
            )
            self.assertEqual(res[0]["cnt"], len(rows), f"row count mismatch for {table_name}")


if __name__ == "__main__":
    unittest.main()
