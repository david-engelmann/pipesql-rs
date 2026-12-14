FROM events
|> WHERE agent_id IN (
  FROM agents
  |> WHERE active = true AND tier = 'gold'
  |> SELECT agent_id
)
|> ORDER BY event_id ASC
