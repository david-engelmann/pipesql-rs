FROM metrics
|> SELECT metric_id, COALESCE(score, - 1.0) AS score_filled, COALESCE(label, 'none') AS label_filled
|> ORDER BY metric_id ASC
