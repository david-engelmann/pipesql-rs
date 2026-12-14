FROM events
|> ORDER BY status ASC, latency_ms DESC, event_id ASC
