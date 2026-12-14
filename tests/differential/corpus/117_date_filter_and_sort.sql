FROM typed_data
|> WHERE event_date >= DATE '2026-01-03'
|> SELECT id, event_date
|> ORDER BY event_date DESC
