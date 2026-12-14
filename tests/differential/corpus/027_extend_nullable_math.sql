FROM metrics
|> EXTEND COALESCE(score, 50.0) + COALESCE(retries, 0) AS composite
|> ORDER BY metric_id ASC
