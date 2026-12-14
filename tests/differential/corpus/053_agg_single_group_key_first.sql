FROM events
|> AGGREGATE COUNT(*) AS cnt, MAX(latency_ms) AS max_ms GROUP BY region
|> ORDER BY region ASC
