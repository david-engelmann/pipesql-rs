FROM orders
|> SELECT order_id, amount * 1.1 AS gross, UPPER(category) AS cat
|> ORDER BY order_id ASC
