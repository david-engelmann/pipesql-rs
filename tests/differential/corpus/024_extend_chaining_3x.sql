FROM orders
|> EXTEND amount * 1.05 AS s1
|> EXTEND s1 + 5.0 AS s2
|> EXTEND s2 / 2.0 AS s3
|> SELECT order_id, s1, s2, s3
|> ORDER BY order_id ASC
