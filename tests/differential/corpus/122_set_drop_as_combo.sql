FROM typed_data
|> AS t
|> SET qty = t.qty + 1
|> DROP event_ts
|> SELECT id, qty, event_date
|> ORDER BY id ASC
