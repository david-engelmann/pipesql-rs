WITH high_orders AS (
  FROM orders
  |> WHERE amount >= 30.0
  |> SELECT agent_id, amount
),
agent_totals AS (
  FROM high_orders
  |> AGGREGATE SUM(amount) AS total GROUP BY agent_id
)
FROM agents
|> AS a
|> INNER JOIN agent_totals AS t ON a.agent_id = t.agent_id
|> SELECT a.agent_id, a.team, t.total
|> ORDER BY agent_id ASC
