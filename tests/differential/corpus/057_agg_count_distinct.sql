FROM events
|> AGGREGATE COUNT(DISTINCT agent_id) AS uniq_agents, COUNT(DISTINCT region) AS uniq_regions GROUP BY status
|> ORDER BY status ASC
