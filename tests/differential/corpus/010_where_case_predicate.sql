FROM events
|> WHERE CASE WHEN status = 'DENY' THEN latency_ms >= 80 ELSE latency_ms >= 30 END
|> ORDER BY event_id ASC
