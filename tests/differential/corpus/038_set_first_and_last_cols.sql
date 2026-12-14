FROM events
|> WHERE event_id <= 3
|> SET event_id = event_id + 1000, ts_epoch = ts_epoch + 1
|> ORDER BY event_id ASC
