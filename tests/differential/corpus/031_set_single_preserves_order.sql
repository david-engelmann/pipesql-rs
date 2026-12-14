FROM events
|> WHERE event_id <= 3
|> SET latency_ms = latency_ms + 1
|> ORDER BY event_id ASC
