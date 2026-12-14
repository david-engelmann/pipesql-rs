FROM typed_data
|> AGGREGATE SUM(price) AS sum_price, SUM(price * qty) AS sum_revenue, COUNT(*) AS rows_cnt
