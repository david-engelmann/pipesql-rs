FROM metrics
|> SELECT metric_id, score
|> ORDER BY score ASC NULLS FIRST, metric_id ASC
