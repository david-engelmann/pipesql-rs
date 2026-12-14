FROM events
|> AGGREGATE SUM(CASE WHEN status = 'DENY' THEN 1 ELSE 0 END) AS denies, SUM(CASE WHEN status = 'ALLOW' THEN 1 ELSE 0 END) AS allows GROUP BY agent_id
|> ORDER BY agent_id ASC
