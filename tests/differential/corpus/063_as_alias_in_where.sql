FROM events
|> AS e
|> WHERE e.status = 'DENY' AND e.latency_ms >= 90
|> ORDER BY e.event_id ASC
