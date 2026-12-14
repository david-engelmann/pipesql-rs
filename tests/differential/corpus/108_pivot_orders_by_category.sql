FROM orders
|> SELECT agent_id, category, amount
|> PIVOT (SUM(amount) FOR category IN ('compute', 'gpu', 'storage'))
|> ORDER BY agent_id ASC
