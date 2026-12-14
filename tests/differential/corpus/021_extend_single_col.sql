FROM events
|> EXTEND latency_ms / 1000.0 AS latency_sec
|> ORDER BY event_id ASC
