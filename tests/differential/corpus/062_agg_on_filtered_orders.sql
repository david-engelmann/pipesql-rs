FROM orders
|> WHERE category IN ('compute', 'gpu')
|> AGGREGATE SUM(amount) AS total_spend GROUP BY agent_id, category
|> ORDER BY agent_id ASC, category ASC
