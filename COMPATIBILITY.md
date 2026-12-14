# Databricks SQL Compatibility Report

`pipesql-rs` was verified offline against **122 scrubbed query responses** captured live from a Databricks Serverless SQL Warehouse (`tests/differential/databricks_live/`). Under `--dialect databricks --strict-column-order`, **122/122 fixtures pass (0 failures)**.

## Summary of Differences & Categorization

### 1. Databricks SQL Language Limitations (17 fixtures — agreement via validation)
Databricks SQL rejects four GoogleSQL Pipe Syntax constructs with `[PARSE_SYNTAX_ERROR] (SQLSTATE: 42601)`. Under `--dialect databricks` (the default), `pipesql` rejects the same constructs with actionable `miette` diagnostics and Databricks-verified rewrite hints, while `--dialect googlesql` continues to accept and lower them:

| Fixture(s) | GoogleSQL Form | Status on Databricks | Databricks-Verified Rewrite (Fixtures `101`–`105`) |
|---|---|---|---|
| `017` | `\|> DISTINCT` | Rejected (`42601`) | `\|> SELECT DISTINCT *` |
| `044`–`050` | `\|> RENAME old [AS] new` | Rejected (`42601`) | `\|> EXTEND old AS new \|> DROP old` |
| `075`–`082` | `\|> WINDOW <fn> OVER (...) AS alias` | Rejected (`42601`) | `\|> EXTEND <fn> OVER (...) AS alias` |
| `092` | `\|> UNION ALL (a), (b)` | Rejected (`42601`) | Chain separate `\|> UNION ALL (...) \|> UNION ALL (...)` stages |

### 2. Engine & Representation Nuances (handled in `pipesql diff`)
- **UTC timestamp formatting:** Databricks formats UTC timestamps as `YYYY-MM-DDTHH:MM:SS.000Z`, whereas DataFusion formats them as `YYYY-MM-DDTHH:MM:SSZ`. The diff normalizer canonicalizes trailing `.000Z` fractional zeros when comparing equivalent instants (`118`, `119`).
- **Float literal division typing (`DECIMAL` vs `Float64`):** Databricks types expressions such as `latency_ms / 1000.0` as `DECIMAL`, whereas DataFusion types them as `Float64`. By default, `pipesql diff` checks compatible numeric type families (`--strict-types` enforces exact arrow/SQL type names).
- **`PIVOT` empty `COUNT(*)` nullability & single-aggregate aliases:** Live Databricks returns `NULL` (not `0`) for empty `COUNT(*)` pivot cells and omits `_<agg>` suffixes when a single aggregate is pivoted; DataFusion lowering matches this behavior (`108`–`110`).
- **Non-deterministic tie-breaking order:** `109_pivot_events_aliased_values` sorts only by `agent_id`, so equal `agent_id` rows can tie-break in either order across engines (`order_sensitive: false` in `109_pivot_events_aliased_values.meta.json`).

### 3. Out of Scope for Local Execution
- **Databricks-only table-valued functions / Unity Catalog procedures (`\|> CALL`):** `pipesql-core` parses, formats, and lowers `\|> CALL tvf(...)` across `datafusion`, `duckdb`, and `ansi`, whereas the embedded local runner only executes built-in DataFusion functions and locally registered Parquet, CSV, JSON, and Delta Lake tables.

## Differential Verification Report

**Summary:** 122/122 passed (0 failed)

| Case | Status | Details |
|---|---|---|
| `001_from_full_scan` | PASS | ok |
| `002_where_eq_and_gt` | PASS | ok |
| `003_where_or_parens` | PASS | ok |
| `004_where_in_list` | PASS | ok |
| `005_where_between` | PASS | ok |
| `006_where_like_prefix` | PASS | ok |
| `007_where_is_null` | PASS | ok |
| `008_where_is_not_null` | PASS | ok |
| `009_where_chained_and_not` | PASS | ok |
| `010_where_case_predicate` | PASS | ok |
| `011_select_subset` | PASS | ok |
| `012_select_reordered_cols` | PASS | ok |
| `013_select_computed_exprs` | PASS | ok |
| `014_select_implicit_alias` | PASS | ok |
| `015_select_distinct_single` | PASS | ok |
| `016_select_distinct_multi` | PASS | ok |
| `017_pipe_distinct_operator` | PASS | ok |
| `018_select_coalesce_nulls` | PASS | ok |
| `019_select_qualified_table_cols` | PASS | ok |
| `020_select_backtick_idents` | PASS | ok |
| `021_extend_single_col` | PASS | ok |
| `022_extend_multi_col` | PASS | ok |
| `023_extend_chaining_2x` | PASS | ok |
| `024_extend_chaining_3x` | PASS | ok |
| `025_extend_then_where` | PASS | ok |
| `026_extend_case_when` | PASS | ok |
| `027_extend_nullable_math` | PASS | ok |
| `028_extend_after_aggregate` | PASS | ok |
| `029_extend_string_concat` | PASS | ok |
| `030_extend_boolean_flag` | PASS | ok |
| `031_set_single_preserves_order` | PASS | ok |
| `032_set_multi_preserves_order` | PASS | ok |
| `033_set_chained_updates` | PASS | ok |
| `034_set_after_extend` | PASS | ok |
| `035_set_nullable_coalesce` | PASS | ok |
| `036_set_then_where` | PASS | ok |
| `037_set_string_transform` | PASS | ok |
| `038_set_first_and_last_cols` | PASS | ok |
| `039_set_cross_column_expr` | PASS | ok |
| `040_set_then_aggregate` | PASS | ok |
| `041_drop_single_col` | PASS | ok |
| `042_drop_multi_cols` | PASS | ok |
| `043_drop_then_extend_same_name` | PASS | ok |
| `044_rename_single_as` | PASS | ok |
| `045_rename_multi_as` | PASS | ok |
| `046_rename_without_as` | PASS | ok |
| `047_rename_then_where_and_order` | PASS | ok |
| `048_drop_then_rename` | PASS | ok |
| `049_rename_then_aggregate` | PASS | ok |
| `050_extend_drop_rename_chain` | PASS | ok |
| `051_agg_ungrouped_counts` | PASS | ok |
| `052_agg_ungrouped_stats` | PASS | ok |
| `053_agg_single_group_key_first` | PASS | ok |
| `054_agg_multi_group_keys_order` | PASS | ok |
| `055_agg_group_only_distinct` | PASS | ok |
| `056_agg_aliased_group_expr` | PASS | ok |
| `057_agg_count_distinct` | PASS | ok |
| `058_agg_then_where_having` | PASS | ok |
| `059_agg_two_level_rollup` | PASS | ok |
| `060_agg_nullable_group_key` | PASS | ok |
| `061_agg_case_inside_sum` | PASS | ok |
| `062_agg_on_filtered_orders` | PASS | ok |
| `063_as_alias_in_where` | PASS | ok |
| `064_inner_join_with_as` | PASS | ok |
| `065_left_join_with_null_rhs` | PASS | ok |
| `066_right_join_subquery` | PASS | ok |
| `067_full_outer_join_subqueries` | PASS | ok |
| `068_cross_join_filtered` | PASS | ok |
| `069_left_semi_join` | PASS | ok |
| `070_left_anti_join` | PASS | ok |
| `071_join_using_clause` | PASS | ok |
| `072_three_way_chained_join` | PASS | ok |
| `073_join_then_aggregate_group_by` | PASS | ok |
| `074_join_subquery_groupby_outer_where` | PASS | ok |
| `075_window_row_number_top1` | PASS | ok |
| `076_window_rank_and_dense_rank` | PASS | ok |
| `077_window_running_sum` | PASS | ok |
| `078_window_lag_lead` | PASS | ok |
| `079_window_partition_avg_extend` | PASS | ok |
| `080_window_two_stages_chained` | PASS | ok |
| `081_window_count_over_nullable` | PASS | ok |
| `082_window_ntile_buckets` | PASS | ok |
| `083_order_by_multi_key` | PASS | ok |
| `084_order_by_nulls_first` | PASS | ok |
| `085_order_by_nulls_last` | PASS | ok |
| `086_order_limit_top3` | PASS | ok |
| `087_order_limit_offset` | PASS | ok |
| `088_order_standalone_offset` | PASS | ok |
| `089_mid_pipe_top_n_then_agg` | PASS | ok |
| `090_union_distinct` | PASS | ok |
| `091_union_all_sorted` | PASS | ok |
| `092_union_multi_branch` | PASS | ok |
| `093_intersect_agents_orders` | PASS | ok |
| `094_except_agents_without_allow` | PASS | ok |
| `095_cte_single_pipe` | PASS | ok |
| `096_cte_chained_two_ctes` | PASS | ok |
| `097_where_in_nested_pipe` | PASS | ok |
| `098_where_exists_nested_pipe` | PASS | ok |
| `099_hybrid_select_base_then_pipes` | PASS | ok |
| `100_parenthesized_from_subquery` | PASS | ok |
| `101_dbx_select_distinct_star` | PASS | ok |
| `102_dbx_rename_via_extend_drop` | PASS | ok |
| `103_dbx_window_via_extend_top1` | PASS | ok |
| `104_dbx_window_lag_lead_extend` | PASS | ok |
| `105_dbx_union_chained_two_stages` | PASS | ok |
| `106_tablesample_100_percent` | PASS | ok |
| `107_tablesample_0_percent` | PASS | ok |
| `108_pivot_orders_by_category` | PASS | ok |
| `109_pivot_events_aliased_values` | PASS | ok |
| `110_unpivot_metrics_exclude_nulls` | PASS | ok |
| `111_empty_table_full_scan` | PASS | ok |
| `112_empty_table_ungrouped_agg` | PASS | ok |
| `113_empty_table_grouped_agg` | PASS | ok |
| `114_empty_filter_with_extend` | PASS | ok |
| `115_decimal_precision_arithmetic` | PASS | ok |
| `116_decimal_aggregate_sum_avg` | PASS | ok |
| `117_date_filter_and_sort` | PASS | ok |
| `118_timestamp_null_ordering_asc` | PASS | ok |
| `119_timestamp_filter_utc_range` | PASS | ok |
| `120_extend_scalar_subquery` | PASS | ok |
| `121_nested_piped_join_and_filter` | PASS | ok |
| `122_set_drop_as_combo` | PASS | ok |
