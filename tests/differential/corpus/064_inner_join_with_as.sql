FROM events
|> AS e
|> INNER JOIN agents AS a ON e.agent_id = a.agent_id
|> WHERE a.active = true
|> SELECT e.event_id, a.team, e.status
|> ORDER BY event_id ASC
