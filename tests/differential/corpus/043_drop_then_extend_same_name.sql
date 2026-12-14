FROM events
|> WHERE event_id <= 3
|> DROP latency_ms
|> EXTEND 999 AS latency_ms
|> ORDER BY event_id ASC
