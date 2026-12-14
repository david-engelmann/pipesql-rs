FROM empty_events
|> AGGREGATE COUNT(*) AS cnt, SUM(latency_ms) AS sum_lat
