FROM events
|> RENAME latency_ms AS lat_ms
|> WHERE lat_ms >= 100
|> ORDER BY lat_ms DESC, event_id ASC
