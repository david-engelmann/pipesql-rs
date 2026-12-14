FROM events
|> WHERE event_id <= 3
|> EXTEND latency_ms * 2 AS scaled
|> SET scaled = scaled + 5
|> ORDER BY event_id ASC
