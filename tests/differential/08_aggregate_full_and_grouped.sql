FROM orders
|> AGGREGATE COUNT(*) AS cnt, SUM(amount) AS total GROUP BY category
|> ORDER BY total DESC
