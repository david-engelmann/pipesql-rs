FROM metrics
|> AGGREGATE COUNT(*) AS cnt, AVG(score) AS avg_score GROUP BY label
|> ORDER BY label ASC NULLS LAST
