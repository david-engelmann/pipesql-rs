FROM metrics
|> WHERE score IS NULL OR label IS NULL
|> ORDER BY metric_id ASC
