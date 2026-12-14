FROM typed_data
|> SELECT id, event_ts
|> ORDER BY event_ts ASC NULLS FIRST, id ASC
