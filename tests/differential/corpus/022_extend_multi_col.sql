FROM orders
|> EXTEND amount * 0.1 AS tax, amount * 1.1 AS total
|> ORDER BY order_id ASC
