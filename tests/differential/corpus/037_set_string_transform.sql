FROM agents
|> SET team = UPPER(team), tier = UPPER(tier)
|> ORDER BY agent_id ASC
