# Live Databricks Capture Runbook — `pipesql-rs`

Everything is pre-validated offline (`tests/differential/corpus/` = **122** sharp-edge Pipe SQL queries verified in DataFusion) so live Databricks spend stays minimal.

## Recommended Warehouse Setup (Minimum Spend)
- **Size:** `2X-Small` **Serverless** SQL Warehouse (instant cold start, billed per second while active).
- **Auto-stop:** `1 minute` (note: `--stop-warehouse` in `scripts/capture_databricks.py` is **opt-in** and OFF by default so shared warehouses are never stopped unintentionally; `--no-stop-warehouse` is also accepted explicitly).
- **Permissions:** `CAN USE` on the warehouse + `CREATE SCHEMA` / `CREATE TABLE` in your target catalog (or default catalog).

## Capture Runbook

1. **Offline dry-run first ($0):**
   ```bash
   python3 scripts/capture_databricks.py --dry-run
   ```

2. **Export credentials cleanly (never commit or log tokens):**
   ```bash
   export DATABRICKS_HOST="https://<your-workspace>.cloud.databricks.com"
   export DATABRICKS_TOKEN="dapi..."
   export DATABRICKS_WAREHOUSE_ID="<warehouse-id>"
   ```

3. **Capture & auto-scrub fixtures (~30–40s total for full corpus; auto-drops temporary schema on exit):**
   ```bash
   python3 scripts/capture_databricks.py \
     --catalog workspace \
     --schema pipesql_capture_tmp \
     --corpus tests/differential/corpus \
     --out tests/differential/databricks_live \
     --concurrency 8 \
     --no-stop-warehouse
   ```
   Use `--only "101_*,108_*"` to recapture only a specific subset without re-running the entire corpus.

4. **Verify zero leaked secrets/URLs/IDs ($0):**
   ```bash
   python3 scripts/capture_databricks.py --verify-scrub tests/differential/databricks_live
   python3 scripts/capture_databricks.py --verify-scrub COMPATIBILITY.md
   ```

5. **Run local DataFusion differential parity & generate compatibility report ($0):**
   ```bash
   cargo run -p pipesql-cli -- diff \
     --fixtures tests/differential/databricks_live \
     --dialect databricks \
     --strict-column-order \
     --markdown-report COMPATIBILITY.md
   ```

## Covered Sharp Edges (122 Queries)
- `001–010`: `FROM`, `WHERE`, booleans, `IS NULL` / `IS NOT NULL`, `CASE WHEN`, `IN`, `BETWEEN`, `LIKE`
- `011–020`: `SELECT`, column reordering, `SELECT DISTINCT`, `|> DISTINCT` (GoogleSQL-only), implicit aliases, backticks
- `021–030`: `EXTEND` single/multi/3-stage chaining, `EXTEND` after `AGGREGATE`, nullable math
- `031–040`: `SET` in-place column ordering, self-referencing, chained `SET`, `EXTEND -> SET` shadowing
- `041–050`: `DROP` + `EXTEND` name reuse, `|> RENAME` (GoogleSQL-only)
- `051–062`: `AGGREGATE` `COUNT(*)` vs `COUNT(nullable)`, `GROUP BY` column order, `COUNT(DISTINCT ...)`, 2-level rollups
- `063–074`: `AS` alias visibility, `INNER`/`LEFT`/`RIGHT`/`FULL`/`CROSS`/`SEMI`/`ANTI` joins, `USING`, 3-way joins, `JOIN + AGGREGATE`
- `075–082`: `|> WINDOW` (GoogleSQL-only)
- `083–089`: `ORDER BY` (`NULLS FIRST`/`LAST`), `LIMIT`/`OFFSET`, standalone `OFFSET`, mid-pipe top-N
- `090–100`: `UNION [ALL|DISTINCT]` (including multi-branch `092`, GoogleSQL-only), `INTERSECT`, `EXCEPT`, `WITH` CTEs, `IN`/`EXISTS` nested pipe subqueries, hybrid `SELECT |> ...`
- `101–105`: Databricks-verified rewrites for `SELECT DISTINCT *`, `EXTEND`/`DROP` rename, `EXTEND ... OVER (...)` windowing, and chained `UNION ALL`
- `106–110`: `TABLESAMPLE` (`100 PERCENT` / `0 PERCENT`), `PIVOT`, and `UNPIVOT`
- `111–114`: Empty-table inputs (`empty_events`) across scan, ungrouped/grouped aggregation, and filtered `EXTEND`
- `115–122`: `DECIMAL(10, 2)` precision arithmetic/aggregates, `DATE`, UTC `TIMESTAMP` null ordering & range filters, scalar subqueries, nested piped joins, and `SET`/`DROP`/`AS` combinations
