FROM events
|> WHERE event_id <= 2
|> EXTEND latency_ms * 2 AS doubled
|> EXTEND doubled + 10 AS final_ms
|> SELECT event_id, doubled, final_ms
|> ORDER BY event_id ASC
