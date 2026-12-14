FROM events
|> AS e
|> WHERE e.event_id <= 4
|> INNER JOIN agents AS a ON e.agent_id = a.agent_id
|> INNER JOIN (
  FROM metrics
  |> AGGREGATE MAX(score) AS max_score GROUP BY agent_id
) AS m ON a.agent_id = m.agent_id
|> SELECT e.event_id, a.team, m.max_score
|> ORDER BY event_id ASC
