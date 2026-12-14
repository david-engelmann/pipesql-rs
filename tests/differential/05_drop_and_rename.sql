FROM events
|> WHERE event_id = 1
|> DROP ts_epoch, region
|> RENAME latency_ms AS lat_ms, status AS outcome
