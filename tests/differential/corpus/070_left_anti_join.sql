FROM agents
|> AS a
|> LEFT ANTI JOIN (
  FROM events
  |> WHERE status = 'ALLOW'
) AS e ON a.agent_id = e.agent_id
|> ORDER BY agent_id ASC
