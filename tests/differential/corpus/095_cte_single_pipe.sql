WITH denied AS (
  FROM events
  |> WHERE status = 'DENY'
)
FROM denied
|> AGGREGATE COUNT(*) AS cnt GROUP BY agent_id
|> ORDER BY agent_id ASC
