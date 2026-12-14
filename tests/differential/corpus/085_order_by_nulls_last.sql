FROM metrics
|> SELECT metric_id, score
|> ORDER BY score DESC NULLS LAST, metric_id ASC
