FROM (
  FROM agents
  |> WHERE tier = 'gold'
  |> SELECT agent_id, team
)
|> AS a
|> CROSS JOIN (
  FROM orders
  |> SELECT DISTINCT category
) AS c
|> SELECT a.agent_id, a.team, c.category
|> ORDER BY agent_id ASC, category ASC
