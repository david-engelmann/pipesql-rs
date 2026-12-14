FROM (
  FROM events
  |> WHERE status = 'DENY'
  |> AGGREGATE COUNT(*) AS denials GROUP BY agent_id
)
|> AS d
|> RIGHT JOIN agents AS a ON d.agent_id = a.agent_id
|> SELECT a.agent_id, a.team, COALESCE(d.denials, 0) AS denials
|> ORDER BY agent_id ASC
