FROM events
|> AGGREGATE COUNT(*) AS cnt, SUM(latency_ms) AS total_ms GROUP BY region, status
|> ORDER BY region ASC, status ASC
