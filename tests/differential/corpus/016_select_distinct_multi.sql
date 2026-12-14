FROM events
|> SELECT DISTINCT agent_id, status
|> ORDER BY agent_id ASC, status ASC
