FROM events
|> WHERE event_id <= 4
|> EXTEND latency_ms * 2 AS doubled
|> EXTEND doubled + 10 AS shifted
|> ORDER BY event_id ASC
