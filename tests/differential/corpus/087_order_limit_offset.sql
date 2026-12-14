FROM events
|> ORDER BY latency_ms DESC, event_id ASC
|> LIMIT 3 OFFSET 2
