FROM events
|> AGGREGATE COUNT(*) AS cnt GROUP BY UPPER(region) AS region_upper
|> ORDER BY region_upper ASC
