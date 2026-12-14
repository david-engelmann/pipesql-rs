FROM `events`
|> WHERE `status` = 'DENY'
|> SELECT `event_id` AS `id_col`, `agent_id`
|> ORDER BY `id_col` ASC
