FROM empty_events
|> AGGREGATE COUNT(*) AS cnt GROUP BY agent_id
|> ORDER BY agent_id ASC
