FROM metrics
|> AGGREGATE COUNT(*) AS all_rows, COUNT(score) AS non_null_scores, COUNT(label) AS non_null_labels
