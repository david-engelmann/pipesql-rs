FROM typed_data
|> WHERE event_ts >= TIMESTAMP '2026-01-02T00:00:00Z'
|> SELECT id, event_ts
|> ORDER BY id ASC
