FROM events
|> WHERE event_id <= 4
|> DROP ts_epoch, region
|> RENAME agent_id AS aid, latency_ms AS ms
|> ORDER BY event_id ASC
