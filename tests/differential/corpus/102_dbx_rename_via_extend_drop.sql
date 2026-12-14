FROM events
|> WHERE event_id <= 3
|> EXTEND latency_ms AS lat_ms
|> DROP latency_ms
|> ORDER BY event_id ASC
