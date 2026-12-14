FROM events
|> SELECT agent_id
|> UNION DISTINCT (
  FROM agents
  |> SELECT agent_id
)
|> ORDER BY agent_id ASC
