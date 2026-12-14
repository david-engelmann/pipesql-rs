FROM (FROM events |> WHERE status = 'DENY' |> SELECT event_id, agent_id, latency_ms)
|> AS d
|> JOIN (FROM agents |> WHERE active = true |> SELECT agent_id, team) AS a ON d.agent_id = a.agent_id
|> WHERE d.latency_ms >= 80
|> SELECT d.event_id, a.team, d.latency_ms
|> ORDER BY event_id ASC
