FROM agents
|> WHERE EXISTS (
  FROM orders
  |> WHERE orders.agent_id = agents.agent_id AND amount >= 60.0
)
|> SELECT agent_id, team
|> ORDER BY agent_id ASC
