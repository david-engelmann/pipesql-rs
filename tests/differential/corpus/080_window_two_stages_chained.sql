FROM events
|> WINDOW ROW_NUMBER() OVER (PARTITION BY agent_id ORDER BY latency_ms DESC, event_id ASC) AS rn
|> WHERE rn <= 2
|> WINDOW SUM(latency_ms) OVER (PARTITION BY agent_id) AS top2_lat
|> SELECT event_id, agent_id, rn, top2_lat
|> ORDER BY event_id ASC
