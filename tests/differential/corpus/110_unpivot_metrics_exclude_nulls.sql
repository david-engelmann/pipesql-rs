FROM metrics
|> SELECT metric_id, score, retries
|> UNPIVOT (val FOR metric_name IN (score, retries))
|> ORDER BY metric_id ASC, metric_name ASC
