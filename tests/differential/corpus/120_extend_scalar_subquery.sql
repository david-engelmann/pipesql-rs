FROM agents
|> EXTEND (FROM orders |> WHERE orders.agent_id = agents.agent_id |> AGGREGATE COALESCE(SUM(amount), 0.0) AS s) AS total_orders
|> SELECT agent_id, total_orders
|> ORDER BY agent_id ASC
