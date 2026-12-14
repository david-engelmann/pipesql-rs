FROM agents
|> SELECT agent_id
|> INTERSECT (
  FROM orders
  |> SELECT agent_id
)
|> ORDER BY agent_id ASC
