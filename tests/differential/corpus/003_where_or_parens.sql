FROM events
|> WHERE (region = 'eu-west' OR region = 'ap-south') AND latency_ms >= 40
|> ORDER BY event_id ASC
