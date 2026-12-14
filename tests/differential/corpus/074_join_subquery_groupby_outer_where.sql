FROM agents
|> AS a
|> LEFT JOIN (
  FROM orders
  |> AGGREGATE SUM(amount) AS total_amt GROUP BY agent_id
) AS o ON a.agent_id = o.agent_id
|> WHERE a.active = true
|> SELECT a.agent_id, COALESCE(o.total_amt, 0.0) AS spend
|> ORDER BY agent_id ASC
