FROM metrics
|> SET score = COALESCE(score, 0.0), label = COALESCE(label, 'unknown')
|> ORDER BY metric_id ASC
