FROM events
|> SELECT region, status
|> DISTINCT
|> ORDER BY region ASC, status ASC
