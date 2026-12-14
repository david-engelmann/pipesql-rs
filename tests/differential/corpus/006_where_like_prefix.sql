FROM events
|> WHERE region LIKE 'us-%'
|> ORDER BY event_id ASC
