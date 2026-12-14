FROM orders
|> WINDOW SUM(amount) OVER (PARTITION BY agent_id ORDER BY order_id ASC) AS running_spend
|> SELECT order_id, agent_id, amount, running_spend
|> ORDER BY order_id ASC
