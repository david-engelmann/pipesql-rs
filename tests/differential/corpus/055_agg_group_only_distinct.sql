FROM events
|> AGGREGATE GROUP BY agent_id, region
|> ORDER BY agent_id ASC, region ASC
