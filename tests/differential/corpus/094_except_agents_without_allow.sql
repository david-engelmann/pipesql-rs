FROM agents
|> SELECT agent_id
|> EXCEPT (
  FROM events
  |> WHERE status = 'ALLOW'
  |> SELECT agent_id
)
|> ORDER BY agent_id ASC
