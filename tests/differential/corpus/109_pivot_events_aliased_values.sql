FROM events
|> SELECT agent_id, status, latency_ms
|> PIVOT (COUNT(*) AS cnt FOR status IN ('ALLOW' AS ok, 'DENY' AS bad))
|> ORDER BY agent_id ASC
