FROM agents
|> RENAME team AS agent_team, tier AS service_tier
|> ORDER BY agent_id ASC
