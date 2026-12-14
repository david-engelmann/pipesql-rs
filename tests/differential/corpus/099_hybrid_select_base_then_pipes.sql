SELECT order_id, agent_id, amount FROM orders WHERE amount >= 25.0
|> EXTEND amount * 2.0 AS doubled
|> AGGREGATE COUNT(*) AS cnt, SUM(doubled) AS sum_doubled GROUP BY agent_id
|> ORDER BY agent_id ASC
