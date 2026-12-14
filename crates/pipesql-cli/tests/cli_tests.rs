use std::path::PathBuf;
use std::process::Command;
use tempfile::TempDir;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_pipesql")
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates")
        .parent()
        .expect("root")
        .to_path_buf()
}

#[test]
fn cli_compile_supports_all_dialects() {
    for dialect in ["datafusion", "duckdb", "ansi"] {
        let out = Command::new(bin())
            .args([
                "compile",
                "--dialect",
                dialect,
                "-e",
                "FROM events |> WHERE status = 'DENY' |> DROP ts_epoch",
            ])
            .output()
            .expect("run pipesql compile");
        assert!(out.status.success(), "compile failed for {dialect}");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("SELECT"));
    }
}

#[test]
fn cli_run_table_json_csv_on_parquet_and_delta() {
    let data = root().join("tests").join("fixtures").join("data");
    let events_pq = data.join("events.parquet");
    let events_delta = data.join("events_delta");

    for (fmt, expected_substr) in [
        ("table", "denials"),
        ("json", "\"agent_id\""),
        ("csv", "agent_id,denials"),
    ] {
        let out = Command::new(bin())
            .args([
                "run",
                "--table",
                &format!("events={}", events_pq.display()),
                "--format",
                fmt,
                "-e",
                "FROM events |> WHERE status = 'DENY' |> AGGREGATE COUNT(*) AS denials GROUP BY agent_id |> ORDER BY denials DESC",
            ])
            .output()
            .expect("run pipesql run");
        assert!(
            out.status.success(),
            "run failed for format {fmt}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains(expected_substr), "stdout: {stdout}");
    }

    let delta_out = Command::new(bin())
        .args([
            "run",
            "--table",
            &format!("events_delta={}", events_delta.display()),
            "--format",
            "json",
            "-e",
            "FROM events_delta |> AGGREGATE COUNT(*) AS n",
        ])
        .output()
        .expect("run delta");
    assert!(delta_out.status.success());
    let stdout = String::from_utf8_lossy(&delta_out.stdout);
    assert!(stdout.contains("12"));
}

#[test]
fn cli_fmt_and_check() {
    let tmp = TempDir::new().expect("tmp");
    let file = tmp.path().join("q.sql");
    std::fs::write(&file, "from events |> where status = 'DENY' |> limit 5").expect("write");

    let check_before = Command::new(bin())
        .args(["fmt", "--check", file.to_str().expect("utf8")])
        .output()
        .expect("fmt check");
    assert!(!check_before.status.success());

    let fmt_write = Command::new(bin())
        .args(["fmt", file.to_str().expect("utf8")])
        .output()
        .expect("fmt");
    assert!(fmt_write.status.success());

    let check_after = Command::new(bin())
        .args(["fmt", "--check", file.to_str().expect("utf8")])
        .output()
        .expect("fmt check after");
    assert!(check_after.status.success());
}

#[test]
fn cli_explain_with_and_without_tables() {
    let data = root().join("tests").join("fixtures").join("data");
    let events_pq = data.join("events.parquet");

    let out = Command::new(bin())
        .args([
            "explain",
            "--table",
            &format!("events={}", events_pq.display()),
            "-e",
            "FROM events |> WHERE status = 'DENY' |> LIMIT 3",
        ])
        .output()
        .expect("explain");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Pipe Stages (2)"));
    assert!(stdout.contains("DataFusion Logical Plan"));
    assert!(stdout.contains("DataFusion Physical Plan"));
}

#[test]
fn cli_diff_passes_differential_directory() {
    let diff_dir = root().join("tests").join("differential");
    let out = Command::new(bin())
        .args([
            "diff",
            "--dialect",
            "googlesql",
            "--fixtures",
            diff_dir.to_str().expect("utf8"),
        ])
        .output()
        .expect("diff");
    assert!(
        out.status.success(),
        "diff failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("0 failed"));
}

#[test]
fn cli_reports_parse_diagnostic_on_bad_sql() {
    let out = Command::new(bin())
        .args(["compile", "-e", "FROM events |> FILTER x = 1"])
        .output()
        .expect("bad compile");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("unknown pipe operator"));

    let run_out = Command::new(bin())
        .args(["run", "-e", "FROM events |> SORT latency_ms DESC"])
        .output()
        .expect("bad run");
    assert!(!run_out.status.success());
    let run_err = String::from_utf8_lossy(&run_out.stderr);
    assert!(run_err.contains("unknown pipe operator"));
    assert!(run_err.contains("ORDER BY"));
}

#[test]
fn cli_supports_stdin_multi_file_fmt_and_diff_json() {
    use std::io::Write;
    use std::process::Stdio;

    let mut child = Command::new(bin())
        .args(["compile", "--dialect", "ansi", "--compact"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn compile stdin");
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(b"FROM events |> DROP ts_epoch")
        .expect("write stdin");
    let compile_out = child.wait_with_output().expect("wait compile");
    assert!(compile_out.status.success());
    assert!(String::from_utf8_lossy(&compile_out.stdout).contains("SELECT * EXCEPT (ts_epoch)"));

    let tmp = TempDir::new().expect("tmp");
    let f1 = tmp.path().join("a.sql");
    let f2 = tmp.path().join("b.sql");
    std::fs::write(&f1, "from a |> where x = 1").expect("write f1");
    std::fs::write(&f2, "FROM b\n|> WHERE y = 2\n").expect("write f2");

    let multi_check = Command::new(bin())
        .args([
            "fmt",
            "--check",
            f1.to_str().expect("f1"),
            f2.to_str().expect("f2"),
        ])
        .output()
        .expect("multi fmt check");
    assert!(!multi_check.status.success());

    let diff_dir = root().join("tests").join("differential");
    let diff_json = Command::new(bin())
        .args([
            "diff",
            "--dialect",
            "googlesql",
            "--fixtures",
            diff_dir.to_str().expect("diff dir"),
            "--json",
        ])
        .output()
        .expect("diff json");
    assert!(diff_json.status.success());
    let parsed: serde_json::Value =
        serde_json::from_slice(&diff_json.stdout).expect("valid diff json");
    assert_eq!(parsed["failed"], 0);
    assert_eq!(parsed["passed"], parsed["total"]);

    // Verify `pipesql check` exit codes
    let check_ok = Command::new(bin())
        .args(["check", "-e", "FROM events |> WHERE status = 'DENY'"])
        .output()
        .expect("check ok");
    assert!(check_ok.status.success());

    let check_dbx_fail = Command::new(bin())
        .args([
            "check",
            "--dialect",
            "databricks",
            "-e",
            "FROM events |> RENAME a AS b",
        ])
        .output()
        .expect("check dbx fail");
    assert_eq!(check_dbx_fail.status.code(), Some(1));

    let check_gsql_ok = Command::new(bin())
        .args([
            "check",
            "--dialect",
            "googlesql",
            "-e",
            "FROM events |> RENAME a AS b",
        ])
        .output()
        .expect("check gsql ok");
    assert!(check_gsql_ok.status.success());

    // Multi-file check: pass & fail
    let ok1 = tmp.path().join("ok1.sql");
    let ok2 = tmp.path().join("ok2.sql");
    let bad = tmp.path().join("bad.sql");
    std::fs::write(&ok1, "FROM events |> WHERE status = 'DENY'").expect("write ok1");
    std::fs::write(&ok2, "FROM events |> SELECT DISTINCT status").expect("write ok2");
    std::fs::write(&bad, "FROM events |> DISTINCT").expect("write bad");

    let multi_check_ok = Command::new(bin())
        .args([
            "check",
            ok1.to_str().expect("ok1"),
            ok2.to_str().expect("ok2"),
        ])
        .output()
        .expect("multi check ok");
    assert_eq!(multi_check_ok.status.code(), Some(0));

    let multi_check_fail = Command::new(bin())
        .args([
            "check",
            ok1.to_str().expect("ok1"),
            bad.to_str().expect("bad"),
        ])
        .output()
        .expect("multi check fail");
    assert_eq!(multi_check_fail.status.code(), Some(1));

    // Exit code 2 contract for invalid `--table` specs, missing files, and bad CLI flags
    let bad_table = Command::new(bin())
        .args(["run", "--table", "events_missing_eq", "-e", "FROM events"])
        .output()
        .expect("bad table");
    assert_eq!(bad_table.status.code(), Some(2));

    let missing_compile = Command::new(bin())
        .args(["compile", "/nonexistent/path/to/query.sql"])
        .output()
        .expect("missing compile file");
    assert_eq!(missing_compile.status.code(), Some(2));

    let missing_check = Command::new(bin())
        .args(["check", "/nonexistent/path/to/query.sql"])
        .output()
        .expect("missing check file");
    assert_eq!(missing_check.status.code(), Some(2));

    let bad_flag = Command::new(bin())
        .args(["check", "--not-a-real-flag"])
        .output()
        .expect("bad flag");
    assert_eq!(bad_flag.status.code(), Some(2));

    // Verify 122/122 Databricks live fixture conformance under default dialect
    let dbx_live = root()
        .join("tests")
        .join("differential")
        .join("databricks_live");
    let dbx_diff = Command::new(bin())
        .args([
            "diff",
            "--fixtures",
            dbx_live.to_str().expect("dbx_live"),
            "--dialect",
            "databricks",
            "--strict-column-order",
            "--json",
        ])
        .output()
        .expect("dbx diff json");
    assert_eq!(dbx_diff.status.code(), Some(0));
    let dbx_parsed: serde_json::Value =
        serde_json::from_slice(&dbx_diff.stdout).expect("valid dbx diff json");
    assert_eq!(dbx_parsed["total"], 122);
    assert_eq!(dbx_parsed["passed"], 122);
    assert_eq!(dbx_parsed["failed"], 0);
}
