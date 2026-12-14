FROM agents
|> AS a
|> LEFT JOIN (
  FROM events
  |> WHERE status = 'DENY'
  |> AGGREGATE COUNT(*) AS denials GROUP BY agent_id
) AS d ON a.agent_id = d.agent_id
|> SELECT a.agent_id, COALESCE(d.denials, 0) AS denials
|> ORDER BY agent_id ASC
