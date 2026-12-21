//! Built-in stdio Language Server Protocol (`pipesql lsp`) for SQL Pipe Syntax (`|>`).

use miette::Diagnostic;
use pipesql_core::{
    check_script, format_script, lower::lower_query, parse_script, rewrite_script, validate_script,
    CompileOptions, Dialect, PipeDialect,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, BufWriter, Write};

/// Run the stdio JSON-RPC Language Server loop until `exit` or EOF.
pub fn run_stdio_lsp(pipe_dialect: PipeDialect) -> i32 {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = BufWriter::new(stdout.lock());

    let mut docs: BTreeMap<String, String> = BTreeMap::new();
    let mut shutdown_requested = false;

    loop {
        let msg = match read_lsp_message(&mut reader) {
            Ok(Some(v)) => v,
            Ok(None) => return 0,
            Err(_) => return 1,
        };

        let method = msg.get("method").and_then(Value::as_str);
        let id = msg.get("id").cloned();

        match method {
            Some("initialize") => {
                if let Some(req_id) = id {
                    let result = json!({
                        "capabilities": {
                            "textDocumentSync": 1,
                            "documentFormattingProvider": true,
                            "hoverProvider": true,
                            "codeActionProvider": true,
                            "completionProvider": {
                                "triggerCharacters": [">", " "]
                            }
                        },
                        "serverInfo": {
                            "name": "pipesql-lsp",
                            "version": env!("CARGO_PKG_VERSION")
                        }
                    });
                    if write_response(&mut writer, req_id, result).is_err() {
                        return 1;
                    }
                }
            }
            Some("initialized") => {}
            Some("shutdown") => {
                shutdown_requested = true;
                if let Some(req_id) = id {
                    if write_response(&mut writer, req_id, Value::Null).is_err() {
                        return 1;
                    }
                }
            }
            Some("exit") => {
                return if shutdown_requested { 0 } else { 1 };
            }
            Some("textDocument/didOpen") => {
                if let Some(td) = msg.pointer("/params/textDocument") {
                    if let (Some(uri), Some(text)) = (
                        td.get("uri").and_then(Value::as_str),
                        td.get("text").and_then(Value::as_str),
                    ) {
                        docs.insert(uri.to_string(), text.to_string());
                        if publish_diagnostics(&mut writer, uri, text, pipe_dialect).is_err() {
                            return 1;
                        }
                    }
                }
            }
            Some("textDocument/didChange") => {
                if let (Some(uri), Some(text)) = (
                    msg.pointer("/params/textDocument/uri")
                        .and_then(Value::as_str),
                    msg.pointer("/params/contentChanges/0/text")
                        .and_then(Value::as_str),
                ) {
                    docs.insert(uri.to_string(), text.to_string());
                    if publish_diagnostics(&mut writer, uri, text, pipe_dialect).is_err() {
                        return 1;
                    }
                }
            }
            Some("textDocument/didClose") => {
                if let Some(uri) = msg
                    .pointer("/params/textDocument/uri")
                    .and_then(Value::as_str)
                {
                    docs.remove(uri);
                    let notif = json!({
                        "jsonrpc": "2.0",
                        "method": "textDocument/publishDiagnostics",
                        "params": {
                            "uri": uri,
                            "diagnostics": []
                        }
                    });
                    if write_lsp_message(&mut writer, &notif).is_err() {
                        return 1;
                    }
                }
            }
            Some("textDocument/formatting") => {
                if let Some(req_id) = id {
                    let result = msg
                        .pointer("/params/textDocument/uri")
                        .and_then(Value::as_str)
                        .and_then(|uri| docs.get(uri))
                        .and_then(|text| {
                            format_script(text).ok().map(|formatted| {
                                let end = offset_to_lsp_position(text, text.len());
                                json!([{
                                    "range": {
                                        "start": { "line": 0, "character": 0 },
                                        "end": end
                                    },
                                    "newText": formatted
                                }])
                            })
                        })
                        .unwrap_or_else(|| json!([]));
                    if write_response(&mut writer, req_id, result).is_err() {
                        return 1;
                    }
                }
            }
            Some("textDocument/codeAction") => {
                if let Some(req_id) = id {
                    let result = msg
                        .pointer("/params/textDocument/uri")
                        .and_then(Value::as_str)
                        .and_then(|uri| docs.get(uri).map(|text| (uri, text)))
                        .and_then(|(uri, text)| {
                            rewrite_script(text, pipe_dialect).ok().and_then(|(rewritten, count)| {
                                if count == 0 {
                                    None
                                } else {
                                    let end = offset_to_lsp_position(text, text.len());
                                    Some(json!([{
                                        "title": format!("Rewrite {count} construct(s) to Databricks-compatible Pipe SQL"),
                                        "kind": "quickfix",
                                        "isPreferred": true,
                                        "edit": {
                                            "changes": {
                                                uri: [{
                                                    "range": {
                                                        "start": { "line": 0, "character": 0 },
                                                        "end": end
                                                    },
                                                    "newText": rewritten
                                                }]
                                            }
                                        }
                                    }]))
                                }
                            })
                        })
                        .unwrap_or_else(|| json!([]));
                    if write_response(&mut writer, req_id, result).is_err() {
                        return 1;
                    }
                }
            }
            Some("textDocument/completion") => {
                if let Some(req_id) = id {
                    let result = completion_items(pipe_dialect);
                    if write_response(&mut writer, req_id, result).is_err() {
                        return 1;
                    }
                }
            }
            Some("textDocument/hover") => {
                if let Some(req_id) = id {
                    let result = msg
                        .pointer("/params/textDocument/uri")
                        .and_then(Value::as_str)
                        .and_then(|uri| docs.get(uri))
                        .map(|text| {
                            let opts = CompileOptions {
                                dialect: Dialect::DataFusion,
                                source_dialect: pipe_dialect,
                                pretty: true,
                            };
                            let compiled_res = parse_script(text)
                                .map_err(pipesql_core::CompileError::from)
                                .and_then(|queries| {
                                    validate_script(&queries, text, pipe_dialect)?;
                                    let mut parts = Vec::with_capacity(queries.len());
                                    for q in &queries {
                                        parts.push(lower_query(q, &opts)?);
                                    }
                                    Ok(parts.join(";\n\n"))
                                });
                            let md = match compiled_res {
                                Ok(compiled) => format!(
                                    "**Compiled SQL (`datafusion` / `{}`):**\n```sql\n{compiled}\n```",
                                    pipe_dialect.as_str()
                                ),
                                Err(err) => format!("**Pipe SQL Diagnostic:**\n`{err}`"),
                            };
                            json!({
                                "contents": {
                                    "kind": "markdown",
                                    "value": md
                                }
                            })
                        })
                        .unwrap_or(Value::Null);
                    if write_response(&mut writer, req_id, result).is_err() {
                        return 1;
                    }
                }
            }
            Some(_) => {
                if let Some(req_id) = id {
                    let err_resp = json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "error": {
                            "code": -32601,
                            "message": "method not supported by pipesql-lsp"
                        }
                    });
                    if write_lsp_message(&mut writer, &err_resp).is_err() {
                        return 1;
                    }
                }
            }
            None => {}
        }
    }
}

fn completion_items(pipe_dialect: PipeDialect) -> Value {
    let mut ops: Vec<(&str, &str, &str)> = vec![
        (
            "WHERE",
            "Filter rows",
            "Keep only rows matching `<predicate>`.",
        ),
        (
            "SELECT",
            "Project columns",
            "Select expressions or `DISTINCT` columns.",
        ),
        (
            "EXTEND",
            "Append columns",
            "Append computed or window columns without dropping existing ones.",
        ),
        (
            "SET",
            "Replace columns",
            "Update existing columns in place (`col = expr`).",
        ),
        (
            "DROP",
            "Remove columns",
            "Exclude one or more columns from the stream.",
        ),
        (
            "AS",
            "Alias table",
            "Assign a table alias visible to downstream pipe stages.",
        ),
        (
            "AGGREGATE",
            "Aggregate rows",
            "Compute aggregate expressions with optional `GROUP BY`.",
        ),
        (
            "ORDER BY",
            "Sort rows",
            "Sort rows with optional `ASC`/`DESC` and `NULLS FIRST`/`LAST`.",
        ),
        ("LIMIT", "Limit rows", "Return at most `N` rows."),
        ("OFFSET", "Skip rows", "Skip the first `N` rows."),
        (
            "JOIN",
            "Inner join",
            "Join with another table or piped subquery.",
        ),
        (
            "LEFT JOIN",
            "Left outer join",
            "Left outer join with another table or piped subquery.",
        ),
        (
            "UNION ALL",
            "Append branch",
            "Concatenate rows from another query branch (duplicates kept).",
        ),
        (
            "INTERSECT",
            "Intersect branch",
            "Keep rows common to both query branches.",
        ),
        (
            "EXCEPT",
            "Subtract branch",
            "Keep rows absent from the right query branch.",
        ),
        (
            "PIVOT",
            "Pivot rows to columns",
            "Rotate row values into columns via an aggregate.",
        ),
        (
            "UNPIVOT",
            "Unpivot columns to rows",
            "Rotate columns into key/value rows.",
        ),
        (
            "TABLESAMPLE",
            "Sample rows",
            "Sample a percentage or count of rows.",
        ),
        ("CALL", "Call TVF", "Invoke a table-valued function."),
    ];
    if pipe_dialect == PipeDialect::GoogleSql {
        ops.extend([
            (
                "DISTINCT",
                "Deduplicate rows (GoogleSQL)",
                "Deduplicate all columns; use `SELECT DISTINCT *` on Databricks.",
            ),
            (
                "RENAME",
                "Rename columns (GoogleSQL)",
                "Rename columns in place; use `EXTEND ... |> DROP ...` on Databricks.",
            ),
            (
                "WINDOW",
                "Window functions (GoogleSQL)",
                "Compute window columns; use `EXTEND` on Databricks.",
            ),
        ]);
    }
    let items: Vec<Value> = ops
        .into_iter()
        .map(|(label, detail, doc)| {
            json!({
                "label": label,
                "kind": 14,
                "detail": detail,
                "documentation": doc
            })
        })
        .collect();
    Value::Array(items)
}

fn publish_diagnostics<W: Write>(
    writer: &mut W,
    uri: &str,
    text: &str,
    pipe_dialect: PipeDialect,
) -> io::Result<()> {
    let diagnostics = match check_script(text, pipe_dialect) {
        Ok(()) => Vec::new(),
        Err(err) => {
            let (start_off, len) = err
                .labels()
                .and_then(|mut it| it.next())
                .map(|l| (l.offset(), l.len().max(1)))
                .unwrap_or((0, 1));
            let start = offset_to_lsp_position(text, start_off);
            let end = offset_to_lsp_position(text, start_off.saturating_add(len));
            let hint = err
                .help()
                .map(|h| format!("\nHint: {h}"))
                .unwrap_or_default();
            let code = err
                .code()
                .map(|c| c.to_string())
                .unwrap_or_else(|| "pipesql".to_string());
            vec![json!({
                "range": { "start": start, "end": end },
                "severity": 1,
                "source": "pipesql",
                "code": code,
                "message": format!("{err}{hint}")
            })]
        }
    };

    let notif = json!({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": {
            "uri": uri,
            "diagnostics": diagnostics
        }
    });
    write_lsp_message(writer, &notif)
}

fn offset_to_lsp_position(text: &str, byte_offset: usize) -> Value {
    let clamped = byte_offset.min(text.len());
    let mut safe_end = clamped;
    while safe_end > 0 && !text.is_char_boundary(safe_end) {
        safe_end -= 1;
    }

    let mut line: u32 = 0;
    let mut character: u32 = 0;
    for ch in text[..safe_end].chars() {
        if ch == '\n' {
            line += 1;
            character = 0;
        } else {
            character += ch.len_utf16() as u32;
        }
    }
    json!({ "line": line, "character": character })
}

fn write_response<W: Write>(writer: &mut W, id: Value, result: Value) -> io::Result<()> {
    let msg = json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    });
    write_lsp_message(writer, &msg)
}

fn write_lsp_message<W: Write>(writer: &mut W, msg: &Value) -> io::Result<()> {
    let body = serde_json::to_string(msg).map_err(io::Error::other)?;
    write!(writer, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
    writer.flush()
}

fn read_lsp_message<R: BufRead>(reader: &mut R) -> io::Result<Option<Value>> {
    let mut content_length: Option<usize> = None;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, val)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("Content-Length") {
                if let Ok(len) = val.trim().parse::<usize>() {
                    content_length = Some(len);
                }
            }
        }
    }

    let Some(len) = content_length else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "missing Content-Length header",
        ));
    };

    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    let parsed: Value = serde_json::from_slice(&buf).map_err(io::Error::other)?;
    Ok(Some(parsed))
}
