FROM events
|> AS ev
|> WHERE ev.status = 'DENY' AND ev.latency_ms >= 150
|> INNER JOIN agents AS ag ON ev.agent_id = ag.agent_id
|> WHERE ag.active = true
|> SELECT ev.event_id, ag.team, ev.latency_ms
|> ORDER BY event_id ASC
