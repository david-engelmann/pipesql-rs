FROM orders
|> EXTEND amount * 1.1 AS gross
|> DROP amount
|> RENAME gross AS final_amount
|> ORDER BY order_id ASC
