FROM events
|> WHERE event_id <= 4
|> SET latency_ms = latency_ms + 10
|> SET latency_ms = latency_ms * 2
|> ORDER BY event_id ASC
