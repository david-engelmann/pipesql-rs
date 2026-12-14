FROM (
  FROM orders
  |> AGGREGATE SUM(amount) AS spend GROUP BY agent_id
)
|> AS o
|> FULL JOIN (
  FROM metrics
  |> WHERE score IS NOT NULL
  |> AGGREGATE AVG(score) AS avg_score GROUP BY agent_id
) AS m ON o.agent_id = m.agent_id
|> SELECT COALESCE(o.agent_id, m.agent_id) AS agent_id, o.spend, m.avg_score
|> ORDER BY agent_id ASC
