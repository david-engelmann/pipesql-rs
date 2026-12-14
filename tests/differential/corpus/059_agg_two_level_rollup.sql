FROM events
|> AGGREGATE COUNT(*) AS cnt GROUP BY agent_id, status
|> AGGREGATE SUM(cnt) AS total_events, COUNT(*) AS status_buckets GROUP BY agent_id
|> ORDER BY agent_id ASC
