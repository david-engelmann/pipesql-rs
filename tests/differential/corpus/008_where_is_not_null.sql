FROM metrics
|> WHERE score IS NOT NULL AND flagged IS NOT NULL
|> ORDER BY metric_id ASC
