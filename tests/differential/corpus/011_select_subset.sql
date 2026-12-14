FROM events
|> SELECT event_id, agent_id, status
|> ORDER BY event_id ASC
