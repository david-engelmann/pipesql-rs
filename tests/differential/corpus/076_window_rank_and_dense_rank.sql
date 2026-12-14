FROM metrics
|> WHERE score IS NOT NULL
|> WINDOW RANK() OVER (ORDER BY score DESC) AS rnk, DENSE_RANK() OVER (ORDER BY score DESC) AS drnk
|> SELECT metric_id, score, rnk, drnk
|> ORDER BY metric_id ASC
