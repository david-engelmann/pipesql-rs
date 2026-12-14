FROM events_delta
|> AS d
|> WHERE d.status = 'DENY'
|> INNER JOIN agents AS a ON d.agent_id = a.agent_id
|> AGGREGATE COUNT(*) AS denials GROUP BY a.team
|> ORDER BY denials DESC, team ASC
