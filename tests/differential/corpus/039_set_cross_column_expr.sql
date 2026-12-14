FROM metrics
|> SET score = COALESCE(score, 0.0) + COALESCE(retries, 0)
|> ORDER BY metric_id ASC
