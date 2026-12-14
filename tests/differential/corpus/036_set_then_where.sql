FROM orders
|> SET amount = amount * 2.0
|> WHERE amount >= 90.0
|> ORDER BY order_id ASC
