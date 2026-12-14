FROM events
|> WHERE status = 'DENY' AND latency_ms > 50
|> ORDER BY event_id ASC
