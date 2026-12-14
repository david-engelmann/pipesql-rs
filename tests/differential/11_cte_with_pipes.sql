WITH active_gold AS (
  FROM agents
  |> WHERE active = true AND tier = 'gold'
  |> SELECT agent_id
)
FROM events
|> WHERE agent_id IN (FROM active_gold)
|> AGGREGATE COUNT(*) AS cnt
