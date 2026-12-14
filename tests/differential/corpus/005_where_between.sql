FROM events
|> WHERE latency_ms BETWEEN 40 AND 120
|> ORDER BY event_id ASC
