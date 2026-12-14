FROM (
  FROM events
  |> WHERE event_id <= 2
  |> SELECT agent_id
)
|> UNION ALL (
  FROM agents
  |> WHERE active = false
  |> SELECT agent_id
)
|> ORDER BY agent_id ASC
