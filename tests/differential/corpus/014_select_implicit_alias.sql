FROM events
|> SELECT event_id AS id_out, latency_ms * 2 AS doubled_ms
|> ORDER BY id_out ASC
