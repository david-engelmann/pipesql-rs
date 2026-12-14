FROM orders
|> WINDOW NTILE(2) OVER (ORDER BY amount ASC, order_id ASC) AS half
|> AGGREGATE COUNT(*) AS cnt, SUM(amount) AS sum_amt GROUP BY half
|> ORDER BY half ASC
