//! Lossless deterministic formatter for SQL Pipe Syntax (`pipesql fmt`).

use crate::ast::{
    Cte, ExprPart, ExprTokenKind, FromClause, InlineJoin, JoinCondition, JoinKind, NullsOrder,
    OrderByItem, PipeOp, Query, QueryBase, RenameItem, SampleUnit, SelectItem, SetAssignment,
    SetOpKind, SetQuantifier, SortDirection, SqlExpr, TableSource,
};
use crate::error::ParseError;
use crate::{parse, parse_script};

/// Format a Pipe SQL string into canonical style while preserving comments.
///
/// ```
/// let formatted = pipesql_core::format_sql("from events |> where x = 1").unwrap();
/// assert_eq!(formatted, "FROM events\n|> WHERE x = 1\n");
/// ```
pub fn format_sql(input: &str) -> Result<String, ParseError> {
    let query = parse(input)?;
    Ok(format_query(&query))
}

/// Format a multi-statement Pipe SQL script deterministically.
pub fn format_script(input: &str) -> Result<String, ParseError> {
    let queries = parse_script(input)?;
    Ok(format_queries(&queries))
}

/// Format a slice of parsed [`Query`] ASTs separated by blank lines.
pub fn format_queries(queries: &[Query]) -> String {
    let rendered: Vec<String> = queries
        .iter()
        .map(|q| format_query(q).trim_end_matches('\n').to_string())
        .collect();
    let mut out = rendered.join("\n\n");
    out.push('\n');
    out
}

/// Format a parsed [`Query`] AST deterministically.
pub fn format_query(query: &Query) -> String {
    let mut out = String::new();
    format_query_into(query, 0, &mut out);
    if query.trailing_semicolon {
        out.push(';');
    }
    for comment in &query.trailing_comments {
        out.push('\n');
        out.push_str(comment);
    }
    out.push('\n');
    out
}

fn push_indent(out: &mut String, indent: usize) {
    for _ in 0..indent {
        out.push_str("  ");
    }
}

fn format_query_into(query: &Query, indent: usize, out: &mut String) {
    for comment in &query.leading_comments {
        push_indent(out, indent);
        out.push_str(comment);
        out.push('\n');
    }

    if !query.ctes.is_empty() {
        push_indent(out, indent);
        out.push_str(if query.with_recursive {
            "WITH RECURSIVE "
        } else {
            "WITH "
        });
        for (idx, cte) in query.ctes.iter().enumerate() {
            if idx > 0 {
                out.push_str(",\n");
                push_indent(out, indent);
            }
            format_cte(cte, indent, out);
        }
        out.push('\n');
    }

    format_base(&query.base, indent, out);

    for stage in &query.stages {
        for comment in &stage.comments {
            out.push('\n');
            push_indent(out, indent);
            out.push_str(comment);
        }
        out.push('\n');
        push_indent(out, indent);
        out.push_str("|> ");
        format_pipe_op(&stage.op, indent, out);
    }
}

fn format_cte(cte: &Cte, indent: usize, out: &mut String) {
    out.push_str(&cte.name.format_pipe());
    if !cte.columns.is_empty() {
        out.push('(');
        for (i, c) in cte.columns.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&c.format_pipe());
        }
        out.push(')');
    }
    out.push_str(" AS (\n");
    format_query_into(&cte.query, indent + 1, out);
    out.push('\n');
    push_indent(out, indent);
    out.push(')');
}

fn format_base(base: &QueryBase, indent: usize, out: &mut String) {
    match base {
        QueryBase::From(from) => {
            push_indent(out, indent);
            out.push_str("FROM ");
            format_from_clause(from, indent, out);
        }
        QueryBase::Select(expr) => {
            push_indent(out, indent);
            out.push_str(&format_expr(expr, indent));
        }
        QueryBase::Values(expr) => {
            push_indent(out, indent);
            out.push_str(&format_expr(expr, indent));
        }
        QueryBase::Subquery { query, alias, .. } => {
            push_indent(out, indent);
            out.push_str("(\n");
            format_query_into(query, indent + 1, out);
            out.push('\n');
            push_indent(out, indent);
            out.push(')');
            if let Some(a) = alias {
                out.push_str(" AS ");
                out.push_str(&a.format_pipe());
            }
        }
    }
}

fn format_from_clause(from: &FromClause, indent: usize, out: &mut String) {
    format_table_source(&from.source, indent, out);
    if let Some(alias) = &from.alias {
        out.push_str(" AS ");
        out.push_str(&alias.format_pipe());
    }
    for join in &from.joins {
        out.push('\n');
        push_indent(out, indent);
        format_inline_join(join, indent, out);
    }
}

fn format_table_source(source: &TableSource, indent: usize, out: &mut String) {
    match source {
        TableSource::Table { parts, .. } => {
            for (i, part) in parts.iter().enumerate() {
                if i > 0 {
                    out.push('.');
                }
                out.push_str(&part.format_pipe());
            }
        }
        TableSource::Subquery { query, .. } => {
            out.push_str("(\n");
            format_query_into(query, indent + 1, out);
            out.push('\n');
            push_indent(out, indent);
            out.push(')');
        }
        TableSource::Function { name, args, .. } => {
            for (i, part) in name.iter().enumerate() {
                if i > 0 {
                    out.push('.');
                }
                out.push_str(&part.format_pipe());
            }
            out.push('(');
            for (i, arg) in args.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&format_expr(arg, indent));
            }
            out.push(')');
        }
    }
}

fn format_inline_join(join: &InlineJoin, indent: usize, out: &mut String) {
    out.push_str(format_join_kind(join.kind));
    out.push(' ');
    format_table_source(&join.target, indent, out);
    if let Some(alias) = &join.alias {
        out.push_str(" AS ");
        out.push_str(&alias.format_pipe());
    }
    if let Some(cond) = &join.condition {
        out.push(' ');
        format_join_condition(cond, indent, out);
    }
}

fn format_join_kind(kind: JoinKind) -> &'static str {
    match kind {
        JoinKind::Inner => "INNER JOIN",
        JoinKind::Left => "LEFT JOIN",
        JoinKind::Right => "RIGHT JOIN",
        JoinKind::Full => "FULL JOIN",
        JoinKind::Cross => "CROSS JOIN",
        JoinKind::LeftSemi => "LEFT SEMI JOIN",
        JoinKind::LeftAnti => "LEFT ANTI JOIN",
        JoinKind::Natural => "NATURAL JOIN",
        JoinKind::NaturalLeft => "NATURAL LEFT JOIN",
        JoinKind::NaturalRight => "NATURAL RIGHT JOIN",
        JoinKind::NaturalFull => "NATURAL FULL JOIN",
    }
}

fn format_join_condition(cond: &JoinCondition, indent: usize, out: &mut String) {
    match cond {
        JoinCondition::On(expr) => {
            out.push_str("ON ");
            out.push_str(&format_expr(expr, indent));
        }
        JoinCondition::Using(cols) => {
            out.push_str("USING (");
            for (i, c) in cols.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&c.format_pipe());
            }
            out.push(')');
        }
    }
}

fn format_pipe_op(op: &PipeOp, indent: usize, out: &mut String) {
    match op {
        PipeOp::Where { predicate } => {
            out.push_str("WHERE ");
            out.push_str(&format_expr(predicate, indent));
        }
        PipeOp::Select { distinct, items } => {
            out.push_str(if *distinct {
                "SELECT DISTINCT "
            } else {
                "SELECT "
            });
            format_select_items(items, indent, out);
        }
        PipeOp::Extend { items } => {
            out.push_str("EXTEND ");
            format_select_items(items, indent, out);
        }
        PipeOp::Set { assignments } => {
            out.push_str("SET ");
            format_set_assignments(assignments, indent, out);
        }
        PipeOp::Drop { columns } => {
            out.push_str("DROP ");
            for (i, c) in columns.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&c.format_pipe());
            }
        }
        PipeOp::Rename { renames } => {
            out.push_str("RENAME ");
            format_rename_items(renames, out);
        }
        PipeOp::As { alias } => {
            out.push_str("AS ");
            out.push_str(&alias.format_pipe());
        }
        PipeOp::Aggregate { items, group_by } => {
            out.push_str("AGGREGATE");
            if !items.is_empty() {
                out.push(' ');
                format_select_items(items, indent, out);
            }
            if !group_by.is_empty() {
                out.push_str(" GROUP BY ");
                format_select_items(group_by, indent, out);
            }
        }
        PipeOp::OrderBy { items } => {
            out.push_str("ORDER BY ");
            format_order_by_items(items, indent, out);
        }
        PipeOp::Limit { count, offset } => {
            if let Some(c) = count {
                out.push_str("LIMIT ");
                out.push_str(&format_expr(c, indent));
                if let Some(off) = offset {
                    out.push_str(" OFFSET ");
                    out.push_str(&format_expr(off, indent));
                }
            } else if let Some(off) = offset {
                out.push_str("OFFSET ");
                out.push_str(&format_expr(off, indent));
            }
        }
        PipeOp::Distinct => {
            out.push_str("DISTINCT");
        }
        PipeOp::Join {
            kind,
            target,
            alias,
            condition,
        } => {
            out.push_str(format_join_kind(*kind));
            out.push(' ');
            format_table_source(target, indent, out);
            if let Some(a) = alias {
                out.push_str(" AS ");
                out.push_str(&a.format_pipe());
            }
            if let Some(cond) = condition {
                out.push(' ');
                format_join_condition(cond, indent, out);
            }
        }
        PipeOp::SetOp {
            op,
            quantifier,
            by_name,
            queries,
        } => {
            out.push_str(match op {
                SetOpKind::Union => "UNION",
                SetOpKind::Intersect => "INTERSECT",
                SetOpKind::Except => "EXCEPT",
            });
            match quantifier {
                SetQuantifier::Default => {}
                SetQuantifier::Distinct => out.push_str(" DISTINCT"),
                SetQuantifier::All => out.push_str(" ALL"),
            }
            if *by_name {
                out.push_str(" BY NAME");
            }
            for (i, q) in queries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(" (\n");
                format_query_into(q, indent + 1, out);
                out.push('\n');
                push_indent(out, indent);
                out.push(')');
            }
        }
        PipeOp::Window { items } => {
            out.push_str("WINDOW ");
            format_select_items(items, indent, out);
        }
        PipeOp::TableSample {
            method,
            amount,
            unit,
            repeatable,
        } => {
            out.push_str("TABLESAMPLE ");
            if let Some(m) = method {
                out.push_str(&m.format_pipe());
                out.push(' ');
            }
            out.push('(');
            out.push_str(&format_expr(amount, indent));
            out.push(' ');
            out.push_str(match unit {
                SampleUnit::Percent => "PERCENT",
                SampleUnit::Rows => "ROWS",
            });
            out.push(')');
            if let Some(seed) = repeatable {
                out.push_str(" REPEATABLE (");
                out.push_str(&format_expr(seed, indent));
                out.push(')');
            }
        }
        PipeOp::Call {
            function,
            args,
            alias,
        } => {
            out.push_str("CALL ");
            for (i, part) in function.iter().enumerate() {
                if i > 0 {
                    out.push('.');
                }
                out.push_str(&part.format_pipe());
            }
            out.push('(');
            for (i, arg) in args.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&format_expr(arg, indent));
            }
            out.push(')');
            if let Some(a) = alias {
                out.push_str(" AS ");
                out.push_str(&a.format_pipe());
            }
        }
        PipeOp::Pivot {
            aggregates,
            for_column,
            values,
        } => {
            out.push_str("PIVOT (");
            format_select_items(aggregates, indent, out);
            out.push_str(" FOR ");
            out.push_str(&for_column.format_pipe());
            out.push_str(" IN (");
            for (i, v) in values.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&format_expr(&v.expr, indent));
                if let Some(a) = &v.alias {
                    out.push_str(" AS ");
                    out.push_str(&a.format_pipe());
                }
            }
            out.push_str("))");
        }
        PipeOp::Unpivot {
            include_nulls,
            value_column,
            name_column,
            columns,
        } => {
            out.push_str("UNPIVOT ");
            if *include_nulls {
                out.push_str("INCLUDE NULLS ");
            }
            out.push('(');
            out.push_str(&value_column.format_pipe());
            out.push_str(" FOR ");
            out.push_str(&name_column.format_pipe());
            out.push_str(" IN (");
            for (i, c) in columns.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&c.column.format_pipe());
                if let Some(a) = &c.alias {
                    out.push_str(" AS ");
                    out.push_str(&a.format_pipe());
                }
            }
            out.push_str("))");
        }
    }
}

fn format_select_items(items: &[SelectItem], indent: usize, out: &mut String) {
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&format_expr(&item.expr, indent));
        if let Some(alias) = &item.alias {
            out.push_str(" AS ");
            out.push_str(&alias.format_pipe());
        }
    }
}

fn format_set_assignments(assignments: &[SetAssignment], indent: usize, out: &mut String) {
    for (i, a) in assignments.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&a.column.format_pipe());
        out.push_str(" = ");
        out.push_str(&format_expr(&a.value, indent));
    }
}

fn format_rename_items(renames: &[RenameItem], out: &mut String) {
    for (i, r) in renames.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&r.old_name.format_pipe());
        out.push_str(" AS ");
        out.push_str(&r.new_name.format_pipe());
    }
}

fn format_order_by_items(items: &[OrderByItem], indent: usize, out: &mut String) {
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&format_expr(&item.expr, indent));
        if let Some(dir) = item.direction {
            out.push_str(match dir {
                SortDirection::Asc => " ASC",
                SortDirection::Desc => " DESC",
            });
        }
        if let Some(nulls) = item.nulls {
            out.push_str(match nulls {
                NullsOrder::First => " NULLS FIRST",
                NullsOrder::Last => " NULLS LAST",
            });
        }
    }
}

pub(crate) fn format_expr(expr: &SqlExpr, indent: usize) -> String {
    let mut out = String::new();
    let mut prev: Option<&ExprPart> = None;
    for part in &expr.parts {
        if let Some(p) = prev {
            if needs_space(p, part) {
                out.push(' ');
            }
        }
        match part {
            ExprPart::Token(t) => out.push_str(&t.text),
            ExprPart::Paren(inner, _) => {
                out.push('(');
                out.push_str(&format_expr(inner, indent));
                out.push(')');
            }
            ExprPart::Subquery(sub, _) => {
                if sub.stages.is_empty() && sub.ctes.is_empty() {
                    out.push('(');
                    let mut tmp = String::new();
                    format_query_into(sub, 0, &mut tmp);
                    out.push_str(tmp.trim());
                    out.push(')');
                } else {
                    out.push_str("(\n");
                    format_query_into(sub, indent + 1, &mut out);
                    out.push('\n');
                    push_indent(&mut out, indent);
                    out.push(')');
                }
            }
        }
        prev = Some(part);
    }
    out
}

pub(crate) fn needs_space(prev: &ExprPart, curr: &ExprPart) -> bool {
    match (prev, curr) {
        (ExprPart::Token(a), ExprPart::Token(b)) => {
            if a.kind == ExprTokenKind::Dot || b.kind == ExprTokenKind::Dot {
                return false;
            }
            if b.kind == ExprTokenKind::Comma || b.kind == ExprTokenKind::Semicolon {
                return false;
            }
            if a.kind == ExprTokenKind::LBracket || b.kind == ExprTokenKind::RBracket {
                return false;
            }
            if b.kind == ExprTokenKind::LBracket {
                return false;
            }
            if a.kind == ExprTokenKind::Operator
                && (a.text == "::" || a.text == "->" || a.text == "->>")
            {
                return false;
            }
            if b.kind == ExprTokenKind::Operator
                && (b.text == "::" || b.text == "->" || b.text == "->>")
            {
                return false;
            }
            true
        }
        (ExprPart::Token(a), ExprPart::Paren(_, _) | ExprPart::Subquery(_, _)) => {
            if a.kind == ExprTokenKind::Word {
                // SQL keywords like IN, EXISTS, AND, OR, NOT, CASE, WHEN, ON, OVER, FILTER, VALUES, AS keep space before `(`;
                // function calls (`COUNT(`, `SUM(`, `COALESCE(`) do not.
                is_space_before_paren_keyword(&a.text)
            } else {
                !(a.kind == ExprTokenKind::Dot || a.kind == ExprTokenKind::LBracket)
            }
        }
        (ExprPart::Paren(_, _) | ExprPart::Subquery(_, _), ExprPart::Token(b)) => {
            !matches!(
                b.kind,
                ExprTokenKind::Comma
                    | ExprTokenKind::Dot
                    | ExprTokenKind::RBracket
                    | ExprTokenKind::Semicolon
            ) && !(b.kind == ExprTokenKind::Operator
                && (b.text == "::" || b.text == "->" || b.text == "->>"))
        }
        (
            ExprPart::Paren(_, _) | ExprPart::Subquery(_, _),
            ExprPart::Paren(_, _) | ExprPart::Subquery(_, _),
        ) => true,
    }
}

fn is_space_before_paren_keyword(word: &str) -> bool {
    matches!(
        word.to_ascii_uppercase().as_str(),
        "IN" | "NOT"
            | "EXISTS"
            | "AND"
            | "OR"
            | "ON"
            | "USING"
            | "AS"
            | "OVER"
            | "FILTER"
            | "WHEN"
            | "THEN"
            | "ELSE"
            | "CASE"
            | "BETWEEN"
            | "LIKE"
            | "ILIKE"
            | "IS"
            | "FROM"
            | "JOIN"
            | "WHERE"
            | "VALUES"
            | "ANY"
            | "ALL"
            | "SOME"
            | "DISTINCT"
    )
}
