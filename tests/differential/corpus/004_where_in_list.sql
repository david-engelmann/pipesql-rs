FROM events
|> WHERE agent_id IN ('a1', 'a4') AND status = 'DENY'
|> ORDER BY event_id ASC
