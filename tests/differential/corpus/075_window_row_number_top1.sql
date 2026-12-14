FROM events
|> WINDOW ROW_NUMBER() OVER (PARTITION BY agent_id ORDER BY latency_ms DESC, event_id ASC) AS rn
|> WHERE rn = 1
|> SELECT agent_id, event_id, latency_ms
|> ORDER BY agent_id ASC
