FROM (
  FROM events
  |> WHERE status = 'DENY'
  |> SELECT event_id, agent_id, latency_ms
) AS d
|> WHERE d.latency_ms >= 80
|> AGGREGATE COUNT(*) AS slow_denials GROUP BY d.agent_id
|> ORDER BY agent_id ASC
