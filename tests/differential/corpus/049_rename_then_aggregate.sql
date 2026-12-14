FROM orders
|> RENAME category AS cat, amount AS amt
|> AGGREGATE SUM(amt) AS total GROUP BY cat
|> ORDER BY cat ASC
