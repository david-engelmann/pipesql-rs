FROM events
|> WHERE events.latency_ms > 100
|> SELECT events.event_id, events.latency_ms
|> ORDER BY event_id ASC
