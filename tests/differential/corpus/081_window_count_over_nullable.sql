FROM metrics
|> WINDOW COUNT(score) OVER (PARTITION BY agent_id) AS valid_scores
|> SELECT metric_id, agent_id, score, valid_scores
|> ORDER BY metric_id ASC
