FROM events
|> AS e
|> WHERE e.status = 'DENY'
|> INNER JOIN agents AS a ON e.agent_id = a.agent_id
|> AGGREGATE COUNT(*) AS denials, AVG(e.latency_ms) AS avg_lat GROUP BY a.team
|> ORDER BY denials DESC, team ASC
