FROM events
|> WHERE event_id <= 3
|> DROP ts_epoch
|> ORDER BY event_id ASC
