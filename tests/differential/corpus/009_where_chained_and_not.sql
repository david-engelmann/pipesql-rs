FROM metrics
|> WHERE NOT COALESCE(flagged, false)
|> WHERE COALESCE(retries, 0) <= 1
|> ORDER BY metric_id ASC
