FROM orders
|> AGGREGATE COUNT(*) AS n, SUM(amount) AS total, AVG(amount) AS avg_amt, MIN(amount) AS min_amt, MAX(amount) AS max_amt
