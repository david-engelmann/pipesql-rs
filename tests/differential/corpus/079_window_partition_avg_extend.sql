FROM orders
|> WINDOW AVG(amount) OVER (PARTITION BY category) AS cat_avg
|> EXTEND amount - cat_avg AS diff_from_avg
|> WHERE diff_from_avg > 0.0
|> SELECT order_id, category, diff_from_avg
|> ORDER BY order_id ASC
