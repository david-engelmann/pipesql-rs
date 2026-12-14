FROM events
|> EXTEND CASE WHEN latency_ms >= 100 THEN 'high' WHEN latency_ms >= 40 THEN 'med' ELSE 'low' END AS bucket
|> SELECT event_id, bucket
|> ORDER BY event_id ASC
