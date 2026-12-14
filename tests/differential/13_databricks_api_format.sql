FROM agents
|> WHERE active = true
|> SELECT agent_id, team, active
|> ORDER BY agent_id ASC
