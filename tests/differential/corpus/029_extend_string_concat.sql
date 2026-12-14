FROM agents
|> EXTEND CONCAT(team, '-', tier) AS badge
|> ORDER BY agent_id ASC
