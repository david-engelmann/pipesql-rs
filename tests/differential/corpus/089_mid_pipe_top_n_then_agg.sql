FROM events
|> ORDER BY latency_ms DESC, event_id ASC
|> LIMIT 5
|> AGGREGATE COUNT(*) AS top5_cnt, MIN(latency_ms) AS cutoff_ms
