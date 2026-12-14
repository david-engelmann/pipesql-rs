FROM events
|> WHERE event_id = 1
|> SET latency_ms = latency_ms + 5, status = LOWER(status)
|> SET latency_ms = latency_ms * 2
|> SELECT event_id, status, latency_ms
