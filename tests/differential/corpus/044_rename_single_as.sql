FROM events
|> WHERE event_id <= 3
|> RENAME latency_ms AS lat_ms
|> ORDER BY event_id ASC
