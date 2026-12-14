FROM (
  FROM events
  |> WHERE event_id = 1
  |> SELECT agent_id
)
|> UNION ALL (
  FROM agents
  |> WHERE agent_id = 'a2'
  |> SELECT agent_id
), (
  FROM orders
  |> WHERE order_id = 104
  |> SELECT agent_id
)
|> ORDER BY agent_id ASC
