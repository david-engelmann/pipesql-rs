FROM events
|> WHERE latency_ms > 999999
|> EXTEND latency_ms * 2 AS doubled
|> SELECT event_id, doubled
