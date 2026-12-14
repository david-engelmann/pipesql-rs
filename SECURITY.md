# Security Policy

## Reporting a Vulnerability

Please **do not** report security vulnerabilities through public GitHub issues.

Instead, please report them via [GitHub Security Advisories](https://github.com/david-engelmann/pipesql-rs/security/advisories/new) or contact the repository maintainer directly.

Please include:
- A description of the vulnerability and affected crate or component (`pipesql-core`, `pipesql-exec`, `pipesql-cli`, `pipesql-py`, or capture tooling).
- Minimal reproduction input (e.g., a Pipe SQL snippet, malformed fixture JSON, or command invocation).
- Any environment details if relevant, **excluding** any personal tokens, hostnames, or credentials.

You can expect an initial acknowledgement within 72 hours and a status update once the issue is reproduced and triaged.

## Secret Scrubbing & Fixture Safety

Because `pipesql-rs` stores recorded Databricks SQL Statement Execution API responses under `tests/differential/databricks_live/`, `scripts/capture_databricks.py` applies an automated scrubbing and verification pipeline before any artifact is accepted.

### What the Scrubber Removes

`scripts/capture_databricks.py` strips or redacts:
- Databricks Personal Access Tokens (`dapi[a-f0-9]+`, `dapi...`)
- Bearer tokens and OAuth/JWT strings (`eyJ[A-Za-z0-9_-]+\.eyJ...`)
- AWS/R2 access keys (`AKIA...`, `ASIA...`, `secret_access_key`)
- Pre-signed URL query parameters and signatures (`X-Amz-Signature`, `X-Amz-Credential`, `X-Amz-Security-Token`, `Signature=`, `AWSAccessKeyId=`, `sig=`)
- Databricks workspace hostnames (`https://dbc-*.cloud.databricks.com` and sibling cloud domains)
- Email addresses (`user@domain`)
- Databricks warehouse IDs, statement IDs, and local user home paths in error messages
- Unscrubbed response fields other than `status.state`, `status.error.error_code`, scrubbed `status.error` error class/SQLSTATE/message, `manifest.schema`, and `result.data_array`

### Continuous Secret Leak Verification

CI runs `python3 scripts/capture_databricks.py --verify-scrub` across all committed fixtures (`tests/differential/`) and reports (`COMPATIBILITY.md`), backed by regression unit tests in `crates/pipesql-py/tests/test_capture_script.py` that plant synthetic tokens, keys, JWTs, signed URLs, emails, and workspace hosts to guarantee zero leaks.
