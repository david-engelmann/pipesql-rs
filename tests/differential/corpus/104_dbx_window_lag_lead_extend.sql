FROM events
|> WHERE agent_id = 'a1'
|> EXTEND LAG(latency_ms) OVER (ORDER BY event_id ASC) AS prev_ms, LEAD(latency_ms) OVER (ORDER BY event_id ASC) AS next_ms
|> SELECT event_id, latency_ms, prev_ms, next_ms
|> ORDER BY event_id ASC
