FROM events
|> EXTEND status = 'DENY' AND latency_ms > 100 AS is_slow_deny
|> SELECT event_id, is_slow_deny
|> ORDER BY event_id ASC
