FROM events
|> SET status = CASE WHEN latency_ms >= 100 THEN 'SLOW_' || status ELSE status END
|> AGGREGATE COUNT(*) AS cnt GROUP BY status
|> ORDER BY status ASC
