FROM agents
|> AS a
|> INNER JOIN (
  FROM orders
  |> AGGREGATE COUNT(*) AS order_cnt GROUP BY agent_id
) AS o USING (agent_id)
|> SELECT agent_id, a.team, o.order_cnt
|> ORDER BY agent_id ASC
