FROM events
|> WHERE event_id <= 3
|> SET status = LOWER(status), latency_ms = latency_ms * 2
|> ORDER BY event_id ASC
