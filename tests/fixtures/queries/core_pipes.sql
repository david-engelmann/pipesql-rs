FROM events
|> WHERE status = 'DENY' AND latency_ms > 50
|> EXTEND latency_ms / 1000.0 AS latency_sec
|> AGGREGATE COUNT(*) AS denials, AVG(latency_sec) AS avg_sec GROUP BY agent_id
|> ORDER BY denials DESC
|> LIMIT 10
