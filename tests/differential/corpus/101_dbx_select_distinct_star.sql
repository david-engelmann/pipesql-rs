FROM events
|> SELECT region, status
|> SELECT DISTINCT *
|> ORDER BY region ASC, status ASC
