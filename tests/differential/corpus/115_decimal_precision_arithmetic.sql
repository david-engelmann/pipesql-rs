FROM typed_data
|> EXTEND price * qty AS line_total
|> SELECT id, price, qty, line_total
|> ORDER BY id ASC
