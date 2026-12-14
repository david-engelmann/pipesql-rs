FROM orders
|> AGGREGATE SUM(amount) AS total, COUNT(*) AS cnt GROUP BY agent_id
|> WHERE total >= 60.0
|> ORDER BY agent_id ASC
