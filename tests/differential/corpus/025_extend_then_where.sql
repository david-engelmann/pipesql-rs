FROM events
|> EXTEND latency_ms * 10 AS latency_x10
|> WHERE latency_x10 >= 1200
|> ORDER BY event_id ASC
