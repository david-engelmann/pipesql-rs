FROM events
|> WHERE event_id <= 3
|> RENAME latency_ms AS lat_ms, status AS outcome
|> ORDER BY event_id ASC
