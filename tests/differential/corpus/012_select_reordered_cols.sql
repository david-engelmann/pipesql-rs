FROM agents
|> SELECT tier, active, team, agent_id
|> ORDER BY agent_id ASC
