FROM orders
|> AGGREGATE SUM(amount) AS sum_amt, COUNT(*) AS cnt GROUP BY agent_id
|> EXTEND sum_amt / cnt AS avg_amt
|> ORDER BY agent_id ASC
