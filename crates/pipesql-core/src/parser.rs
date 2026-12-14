//! Recursive-descent parser for SQL Pipe Syntax (`|>`).

use crate::ast::{
    Cte, ExprPart, ExprToken, ExprTokenKind, FromClause, Ident, IdentKind, InlineJoin,
    JoinCondition, JoinKind, NullsOrder, OrderByItem, PipeOp, PipeStage, PivotValue, Position,
    Query, QueryBase, RenameItem, SampleUnit, SelectItem, SetAssignment, SetOpKind, SetQuantifier,
    SortDirection, Span, SqlExpr, TableSource, UnpivotColumn,
};
use crate::error::ParseError;
use crate::lexer::{Token, TokenKind};

/// Parse a tokenized SQL Pipe Syntax query into a [`Query`] AST.
pub fn parse_query(input: &str, tokens: &[Token]) -> Result<Query, ParseError> {
    let mut parser = Parser::new(input, tokens);
    let query = parser.parse_query_top()?;
    Ok(query)
}

/// Parse a tokenized multi-statement SQL Pipe Syntax script into a list of [`Query`] ASTs.
pub fn parse_script(input: &str, tokens: &[Token]) -> Result<Vec<Query>, ParseError> {
    let mut parser = Parser::new(input, tokens);
    parser.parse_script_top()
}

struct Parser<'a> {
    src: &'a str,
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str, tokens: &'a [Token]) -> Self {
        Self {
            src,
            tokens,
            pos: 0,
        }
    }

    fn eof_span(&self) -> Span {
        if let Some(last) = self.tokens.last() {
            Span::new(
                last.span.end,
                last.span.end,
                last.span.end_pos,
                last.span.end_pos,
            )
        } else {
            let p = Position { line: 1, column: 1 };
            Span::new(0, 0, p, p)
        }
    }

    fn collect_comments(&mut self) -> Vec<String> {
        let mut comments = Vec::new();
        while let Some(tok) = self.tokens.get(self.pos) {
            match &tok.kind {
                TokenKind::LineComment(c) | TokenKind::BlockComment(c) => {
                    comments.push(c.clone());
                    self.pos += 1;
                }
                _ => break,
            }
        }
        comments
    }

    fn skip_comments(&mut self) {
        while let Some(tok) = self.tokens.get(self.pos) {
            if tok.kind.is_comment() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<&Token> {
        let mut idx = self.pos;
        while let Some(tok) = self.tokens.get(idx) {
            if !tok.kind.is_comment() {
                return Some(tok);
            }
            idx += 1;
        }
        None
    }

    fn peek_nth(&self, n: usize) -> Option<&Token> {
        let mut idx = self.pos;
        let mut seen = 0;
        while let Some(tok) = self.tokens.get(idx) {
            if !tok.kind.is_comment() {
                if seen == n {
                    return Some(tok);
                }
                seen += 1;
            }
            idx += 1;
        }
        None
    }

    fn next(&mut self) -> Option<&Token> {
        self.skip_comments();
        let tok = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(tok)
    }

    fn peek_is_keyword(&self, kw: &str) -> bool {
        matches!(
            self.peek().map(|t| &t.kind),
            Some(TokenKind::Word(w)) if w.eq_ignore_ascii_case(kw)
        )
    }

    fn peek_nth_is_keyword(&self, n: usize, kw: &str) -> bool {
        matches!(
            self.peek_nth(n).map(|t| &t.kind),
            Some(TokenKind::Word(w)) if w.eq_ignore_ascii_case(kw)
        )
    }

    fn consume_keyword(&mut self, kw: &str) -> Option<Span> {
        if self.peek_is_keyword(kw) {
            self.next().map(|t| t.span)
        } else {
            None
        }
    }

    fn expect_keyword(&mut self, kw: &str) -> Result<Span, ParseError> {
        if let Some(span) = self.consume_keyword(kw) {
            Ok(span)
        } else {
            self.unexpected_here(format!("keyword `{kw}`"))
        }
    }

    fn expect_kind(&mut self, kind: &TokenKind, expected: &str) -> Result<Span, ParseError> {
        if let Some(tok) = self.peek() {
            if &tok.kind == kind {
                let span = tok.span;
                self.next();
                return Ok(span);
            }
        }
        self.unexpected_here(expected)
    }

    fn unexpected_here<T>(&self, expected: impl Into<String>) -> Result<T, ParseError> {
        if let Some(tok) = self.peek() {
            Err(ParseError::unexpected_token(
                self.src,
                tok.span,
                expected,
                format!("`{}`", tok.kind.display_text()),
                None,
            ))
        } else {
            Err(ParseError::unexpected_eof(
                self.src,
                self.eof_span(),
                expected,
            ))
        }
    }

    fn parse_query_top(&mut self) -> Result<Query, ParseError> {
        let mut query = self.parse_query_inner(false)?;
        query.trailing_comments.extend(self.collect_comments());
        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Semicolon)) {
            let semi = self.next();
            if let Some(s) = semi {
                query.span = query.span.merge(s.span);
            }
            query.trailing_semicolon = true;
            query.trailing_comments.extend(self.collect_comments());
        }
        if let Some(tok) = self.peek() {
            return Err(ParseError::unexpected_token(
                self.src,
                tok.span,
                "end of query or `|>`",
                format!("`{}`", tok.kind.display_text()),
                Some("Ensure pipe stages are separated with `|>`.".to_string()),
            ));
        }
        Ok(query)
    }

    fn parse_script_top(&mut self) -> Result<Vec<Query>, ParseError> {
        let mut queries: Vec<Query> = Vec::new();
        loop {
            while matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Semicolon)) {
                self.next();
            }
            if self.peek().is_none() {
                if let Some(last) = queries.last_mut() {
                    last.trailing_comments.extend(self.collect_comments());
                }
                break;
            }
            let mut query = self.parse_query_inner(false)?;
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Semicolon)) {
                if let Some(s) = self.next() {
                    query.span = query.span.merge(s.span);
                }
                query.trailing_semicolon = true;
                queries.push(query);
            } else {
                query.trailing_comments.extend(self.collect_comments());
                if let Some(tok) = self.peek() {
                    return Err(ParseError::unexpected_token(
                        self.src,
                        tok.span,
                        "end of query, `;`, or `|>`",
                        format!("`{}`", tok.kind.display_text()),
                        Some(
                            "Ensure statements are separated with `;` and pipe stages use `|>`."
                                .to_string(),
                        ),
                    ));
                }
                queries.push(query);
                break;
            }
        }
        if queries.is_empty() {
            return Err(ParseError::EmptyInput);
        }
        Ok(queries)
    }

    fn parse_query_inner(&mut self, stop_at_pipe_in_setop: bool) -> Result<Query, ParseError> {
        let leading_comments = self.collect_comments();

        let (with_recursive, ctes, with_start) = if let Some(w_span) = self.consume_keyword("WITH")
        {
            let recursive = self.consume_keyword("RECURSIVE").is_some();
            let ctes = self.parse_cte_list()?;
            (recursive, ctes, Some(w_span))
        } else {
            (false, Vec::new(), None)
        };

        let base = self.parse_query_base()?;
        let start_span = with_start.unwrap_or_else(|| base.span());
        let mut end_span = base.span();

        let mut stages = Vec::new();
        let mut trailing_comments = Vec::new();
        if !stop_at_pipe_in_setop {
            loop {
                let stage_comments = self.collect_comments();
                if !matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Pipe)) {
                    trailing_comments = stage_comments;
                    break;
                }
                let pipe_tok = self.next();
                let pipe_span = pipe_tok.map(|t| t.span).unwrap_or_else(|| self.eof_span());
                let (op, op_end) = self.parse_pipe_op(pipe_span)?;
                let full_span = pipe_span.merge(op_end);
                end_span = full_span;
                stages.push(PipeStage {
                    comments: stage_comments,
                    op,
                    span: full_span,
                });
            }
        }

        // Handle optional trailing semicolon inside parenthesized queries? No, top handles semicolon.
        Ok(Query {
            leading_comments,
            with_recursive,
            ctes,
            base,
            stages,
            trailing_semicolon: false,
            trailing_comments,
            span: start_span.merge(end_span),
        })
    }

    fn parse_cte_list(&mut self) -> Result<Vec<Cte>, ParseError> {
        let mut ctes = Vec::new();
        loop {
            let name = self.parse_ident("CTE name")?;
            let mut columns = Vec::new();
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LParen)) {
                self.next();
                loop {
                    columns.push(self.parse_ident("CTE column name")?);
                    if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Comma)) {
                        self.next();
                    } else {
                        break;
                    }
                }
                self.expect_kind(&TokenKind::RParen, "`)`")?;
            }
            self.expect_keyword("AS")?;
            self.expect_kind(&TokenKind::LParen, "`(`")?;
            let sub_query = self.parse_query_inner(false)?;
            let close_span = self.expect_kind(&TokenKind::RParen, "`)`")?;
            let span = name.span.merge(close_span);
            ctes.push(Cte {
                name,
                columns,
                query: Box::new(sub_query),
                span,
            });
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Comma)) {
                self.next();
            } else {
                break;
            }
        }
        Ok(ctes)
    }

    fn parse_query_base(&mut self) -> Result<QueryBase, ParseError> {
        if let Some(from_span) = self.consume_keyword("FROM") {
            let from = self.parse_from_clause(from_span)?;
            Ok(QueryBase::From(from))
        } else if self.peek_is_keyword("SELECT") {
            let expr = self.parse_expr_until(|p| p.at_query_base_end())?;
            Ok(QueryBase::Select(expr))
        } else if self.peek_is_keyword("VALUES") {
            let expr = self.parse_expr_until(|p| p.at_query_base_end())?;
            Ok(QueryBase::Values(expr))
        } else if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LParen)) {
            let open_span = self
                .next()
                .map(|t| t.span)
                .unwrap_or_else(|| self.eof_span());
            let sub = self.parse_query_inner(false)?;
            let close_span = self.expect_kind(&TokenKind::RParen, "`)`")?;
            let alias = self.parse_optional_table_alias()?;
            let end_span = alias.as_ref().map(|a| a.span).unwrap_or(close_span);
            Ok(QueryBase::Subquery {
                query: Box::new(sub),
                alias,
                span: open_span.merge(end_span),
            })
        } else {
            self.unexpected_here("`FROM`, `SELECT`, `WITH`, `VALUES`, or `(`")
        }
    }

    fn at_query_base_end(&self) -> bool {
        matches!(
            self.peek().map(|t| &t.kind),
            None | Some(TokenKind::Pipe | TokenKind::Semicolon | TokenKind::RParen)
        )
    }

    fn parse_from_clause(&mut self, from_span: Span) -> Result<FromClause, ParseError> {
        let source = self.parse_table_source()?;
        let alias = self.parse_optional_table_alias()?;
        let mut end_span = alias
            .as_ref()
            .map(|a| a.span)
            .unwrap_or_else(|| source.span());

        let mut joins = Vec::new();
        while let Some((kind, join_start)) = self.try_parse_join_prefix() {
            let target = self.parse_table_source()?;
            let j_alias = self.parse_optional_table_alias()?;
            let condition = self.parse_optional_join_condition(false)?;
            let j_end = condition
                .as_ref()
                .map(|c| match c {
                    JoinCondition::On(e) => e.span,
                    JoinCondition::Using(cols) => {
                        cols.last().map(|i| i.span).unwrap_or_else(|| target.span())
                    }
                })
                .or(j_alias.as_ref().map(|a| a.span))
                .unwrap_or_else(|| target.span());
            end_span = j_end;
            joins.push(InlineJoin {
                kind,
                target,
                alias: j_alias,
                condition,
                span: join_start.merge(j_end),
            });
        }

        Ok(FromClause {
            source,
            alias,
            joins,
            span: from_span.merge(end_span),
        })
    }

    fn parse_table_source(&mut self) -> Result<TableSource, ParseError> {
        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LParen)) {
            let open_span = self
                .next()
                .map(|t| t.span)
                .unwrap_or_else(|| self.eof_span());
            let sub = self.parse_query_inner(false)?;
            let close_span = self.expect_kind(&TokenKind::RParen, "`)`")?;
            return Ok(TableSource::Subquery {
                query: Box::new(sub),
                span: open_span.merge(close_span),
            });
        }

        let parts = self.parse_qualified_ident("table name")?;
        let start = parts
            .first()
            .map(|p| p.span)
            .unwrap_or_else(|| self.eof_span());
        let mut end = parts.last().map(|p| p.span).unwrap_or(start);

        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LParen)) {
            self.next();
            let args = self.parse_comma_expr_list_until_rparen()?;
            let close_span = self.expect_kind(&TokenKind::RParen, "`)`")?;
            end = close_span;
            return Ok(TableSource::Function {
                name: parts,
                args,
                span: start.merge(end),
            });
        }

        Ok(TableSource::Table {
            parts,
            span: start.merge(end),
        })
    }

    fn parse_optional_table_alias(&mut self) -> Result<Option<Ident>, ParseError> {
        if self.consume_keyword("AS").is_some() {
            return Ok(Some(self.parse_ident("table alias")?));
        }
        let Some(tok) = self.peek() else {
            return Ok(None);
        };
        match &tok.kind {
            TokenKind::QuotedIdent(_) | TokenKind::BacktickIdent(_) => {
                Ok(Some(self.parse_ident("table alias")?))
            }
            TokenKind::Word(w) if !is_table_alias_terminator(w) => {
                Ok(Some(self.parse_ident("table alias")?))
            }
            _ => Ok(None),
        }
    }

    fn parse_pipe_op(&mut self, pipe_span: Span) -> Result<(PipeOp, Span), ParseError> {
        let Some(tok) = self.peek().cloned() else {
            return Err(ParseError::unexpected_eof(
                self.src,
                pipe_span,
                "pipe operator after `|>`",
            ));
        };

        let TokenKind::Word(kw) = &tok.kind else {
            return Err(ParseError::unexpected_token(
                self.src,
                tok.span,
                "pipe operator keyword",
                format!("`{}`", tok.kind.display_text()),
                None,
            ));
        };

        let upper = kw.to_ascii_uppercase();
        match upper.as_str() {
            "WHERE" => {
                self.next();
                let predicate = self.parse_expr_until(|p| p.at_stage_end())?;
                let end = predicate.span;
                Ok((PipeOp::Where { predicate }, end))
            }
            "SELECT" => {
                self.next();
                let distinct = self.consume_keyword("DISTINCT").is_some();
                let items = self.parse_select_items(false)?;
                let end = items.last().map(|i| i.span).unwrap_or_else(|| tok.span);
                Ok((PipeOp::Select { distinct, items }, end))
            }
            "EXTEND" => {
                self.next();
                let items = self.parse_select_items(false)?;
                let end = items.last().map(|i| i.span).unwrap_or_else(|| tok.span);
                Ok((PipeOp::Extend { items }, end))
            }
            "SET" => {
                self.next();
                let assignments = self.parse_set_assignments()?;
                let end = assignments
                    .last()
                    .map(|a| a.span)
                    .unwrap_or_else(|| tok.span);
                Ok((PipeOp::Set { assignments }, end))
            }
            "DROP" => {
                self.next();
                let columns = self.parse_ident_list("column name")?;
                let end = columns.last().map(|c| c.span).unwrap_or_else(|| tok.span);
                Ok((PipeOp::Drop { columns }, end))
            }
            "RENAME" => {
                self.next();
                let renames = self.parse_rename_items()?;
                let end = renames.last().map(|r| r.span).unwrap_or_else(|| tok.span);
                Ok((PipeOp::Rename { renames }, end))
            }
            "AS" => {
                self.next();
                let alias = self.parse_ident("table alias")?;
                let end = alias.span;
                Ok((PipeOp::As { alias }, end))
            }
            "AGGREGATE" => {
                self.next();
                let items = if self.peek_is_keyword("GROUP") {
                    Vec::new()
                } else {
                    self.parse_select_items(true)?
                };
                let group_by = if self.consume_keyword("GROUP").is_some() {
                    self.expect_keyword("BY")?;
                    self.parse_select_items(false)?
                } else {
                    Vec::new()
                };
                if items.is_empty() && group_by.is_empty() {
                    return Err(ParseError::invalid_syntax(
                        self.src,
                        tok.span,
                        "AGGREGATE requires at least one aggregate expression or GROUP BY column",
                        None,
                    ));
                }
                let end = group_by
                    .last()
                    .or_else(|| items.last())
                    .map(|i| i.span)
                    .unwrap_or(tok.span);
                Ok((PipeOp::Aggregate { items, group_by }, end))
            }
            "ORDER" => {
                self.next();
                self.expect_keyword("BY")?;
                let items = self.parse_order_by_items()?;
                let end = items.last().map(|i| i.span).unwrap_or_else(|| tok.span);
                Ok((PipeOp::OrderBy { items }, end))
            }
            "LIMIT" => {
                self.next();
                let count =
                    self.parse_expr_until(|p| p.at_stage_end() || p.peek_is_keyword("OFFSET"))?;
                let mut end = count.span;
                let offset = if self.consume_keyword("OFFSET").is_some() {
                    let off = self.parse_expr_until(|p| p.at_stage_end())?;
                    end = off.span;
                    Some(off)
                } else {
                    None
                };
                Ok((
                    PipeOp::Limit {
                        count: Some(count),
                        offset,
                    },
                    end,
                ))
            }
            "OFFSET" => {
                self.next();
                let off = self.parse_expr_until(|p| p.at_stage_end())?;
                let end = off.span;
                Ok((
                    PipeOp::Limit {
                        count: None,
                        offset: Some(off),
                    },
                    end,
                ))
            }
            "DISTINCT" => {
                self.next();
                Ok((PipeOp::Distinct, tok.span))
            }
            "JOIN" | "INNER" | "LEFT" | "RIGHT" | "FULL" | "CROSS" | "NATURAL" | "SEMI"
            | "ANTI" => {
                let (kind, start_span) = self.try_parse_join_prefix().ok_or_else(|| {
                    ParseError::unexpected_token(
                        self.src,
                        tok.span,
                        "JOIN clause",
                        format!("`{}`", tok.kind.display_text()),
                        None,
                    )
                })?;
                let target = self.parse_table_source()?;
                let alias = self.parse_optional_table_alias()?;
                let condition = self.parse_optional_join_condition(true)?;
                let end = condition
                    .as_ref()
                    .map(|c| match c {
                        JoinCondition::On(e) => e.span,
                        JoinCondition::Using(cols) => {
                            cols.last().map(|i| i.span).unwrap_or_else(|| target.span())
                        }
                    })
                    .or(alias.as_ref().map(|a| a.span))
                    .unwrap_or_else(|| target.span());
                Ok((
                    PipeOp::Join {
                        kind,
                        target,
                        alias,
                        condition,
                    },
                    start_span.merge(end),
                ))
            }
            "UNION" | "INTERSECT" | "EXCEPT" => {
                let (op, op_span) = self.parse_set_op_kind()?;
                let quantifier = if self.consume_keyword("ALL").is_some() {
                    SetQuantifier::All
                } else if self.consume_keyword("DISTINCT").is_some() {
                    SetQuantifier::Distinct
                } else {
                    SetQuantifier::Default
                };
                let by_name = if self.consume_keyword("BY").is_some() {
                    self.expect_keyword("NAME")?;
                    true
                } else {
                    false
                };
                let queries = self.parse_set_op_queries()?;
                let end = queries.last().map(|q| q.span).unwrap_or(op_span);
                Ok((
                    PipeOp::SetOp {
                        op,
                        quantifier,
                        by_name,
                        queries,
                    },
                    end,
                ))
            }
            "WINDOW" => {
                self.next();
                let items = self.parse_select_items(false)?;
                let end = items.last().map(|i| i.span).unwrap_or_else(|| tok.span);
                Ok((PipeOp::Window { items }, end))
            }
            "TABLESAMPLE" => {
                self.next();
                let method = if !matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LParen)) {
                    Some(self.parse_ident("sampling method")?)
                } else {
                    None
                };
                self.expect_kind(&TokenKind::LParen, "`(`")?;
                let amount = self.parse_expr_until(|p| {
                    p.peek_is_keyword("PERCENT")
                        || p.peek_is_keyword("ROWS")
                        || matches!(p.peek().map(|t| &t.kind), Some(TokenKind::RParen))
                })?;
                let unit = if self.consume_keyword("PERCENT").is_some() {
                    SampleUnit::Percent
                } else if self.consume_keyword("ROWS").is_some() {
                    SampleUnit::Rows
                } else {
                    return self.unexpected_here("`PERCENT` or `ROWS`");
                };
                let mut end = self.expect_kind(&TokenKind::RParen, "`)`")?;
                let repeatable = if self.consume_keyword("REPEATABLE").is_some() {
                    self.expect_kind(&TokenKind::LParen, "`(`")?;
                    let seed = self.parse_expr_until(|p| {
                        matches!(p.peek().map(|t| &t.kind), Some(TokenKind::RParen))
                    })?;
                    end = self.expect_kind(&TokenKind::RParen, "`)`")?;
                    Some(seed)
                } else {
                    None
                };
                Ok((
                    PipeOp::TableSample {
                        method,
                        amount,
                        unit,
                        repeatable,
                    },
                    end,
                ))
            }
            "CALL" => {
                self.next();
                let function = self.parse_qualified_ident("table-valued function name")?;
                let mut end = function.last().map(|i| i.span).unwrap_or_else(|| tok.span);
                let args = if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LParen)) {
                    self.next();
                    let list = self.parse_comma_expr_list_until_rparen()?;
                    end = self.expect_kind(&TokenKind::RParen, "`)`")?;
                    list
                } else {
                    Vec::new()
                };
                let alias = self.parse_optional_table_alias()?;
                if let Some(a) = &alias {
                    end = a.span;
                }
                Ok((
                    PipeOp::Call {
                        function,
                        args,
                        alias,
                    },
                    end,
                ))
            }
            "PIVOT" => {
                self.next();
                self.expect_kind(&TokenKind::LParen, "`(`")?;
                let mut aggregates = Vec::new();
                loop {
                    let raw_expr = self.parse_expr_until(|p| {
                        p.peek_is_keyword("FOR")
                            || matches!(
                                p.peek().map(|t| &t.kind),
                                Some(TokenKind::Comma | TokenKind::RParen)
                            )
                    })?;
                    aggregates.push(split_select_alias(raw_expr));
                    if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Comma)) {
                        self.next();
                    } else {
                        break;
                    }
                }
                self.expect_keyword("FOR")?;
                let for_column = self.parse_ident("pivot column name")?;
                self.expect_keyword("IN")?;
                self.expect_kind(&TokenKind::LParen, "`(`")?;
                let mut values = Vec::new();
                loop {
                    let raw_val = self.parse_expr_until(|p| {
                        matches!(
                            p.peek().map(|t| &t.kind),
                            Some(TokenKind::Comma | TokenKind::RParen)
                        )
                    })?;
                    let item = split_select_alias(raw_val);
                    values.push(PivotValue {
                        expr: item.expr,
                        alias: item.alias,
                        span: item.span,
                    });
                    if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Comma)) {
                        self.next();
                        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::RParen)) {
                            break;
                        }
                    } else {
                        break;
                    }
                }
                self.expect_kind(&TokenKind::RParen, "`)`")?;
                let end = self.expect_kind(&TokenKind::RParen, "`)`")?;
                Ok((
                    PipeOp::Pivot {
                        aggregates,
                        for_column,
                        values,
                    },
                    end,
                ))
            }
            "UNPIVOT" => {
                self.next();
                let include_nulls = if self.consume_keyword("INCLUDE").is_some() {
                    self.expect_keyword("NULLS")?;
                    true
                } else if self.consume_keyword("EXCLUDE").is_some() {
                    self.expect_keyword("NULLS")?;
                    false
                } else {
                    false
                };
                self.expect_kind(&TokenKind::LParen, "`(`")?;
                let value_column = self.parse_ident("unpivot value column")?;
                self.expect_keyword("FOR")?;
                let name_column = self.parse_ident("unpivot name column")?;
                self.expect_keyword("IN")?;
                self.expect_kind(&TokenKind::LParen, "`(`")?;
                let mut columns = Vec::new();
                loop {
                    let column = self.parse_ident("unpivot source column")?;
                    let alias = if self.consume_keyword("AS").is_some()
                        || matches!(
                            self.peek().map(|t| &t.kind),
                            Some(
                                TokenKind::Word(_)
                                    | TokenKind::QuotedIdent(_)
                                    | TokenKind::BacktickIdent(_)
                            )
                        ) {
                        Some(self.parse_ident("unpivot label alias")?)
                    } else {
                        None
                    };
                    let span = alias
                        .as_ref()
                        .map(|a| column.span.merge(a.span))
                        .unwrap_or(column.span);
                    columns.push(UnpivotColumn {
                        column,
                        alias,
                        span,
                    });
                    if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Comma)) {
                        self.next();
                        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::RParen)) {
                            break;
                        }
                    } else {
                        break;
                    }
                }
                self.expect_kind(&TokenKind::RParen, "`)`")?;
                let end = self.expect_kind(&TokenKind::RParen, "`)`")?;
                Ok((
                    PipeOp::Unpivot {
                        include_nulls,
                        value_column,
                        name_column,
                        columns,
                    },
                    end,
                ))
            }
            _ => Err(ParseError::unknown_operator(self.src, tok.span, kw.clone())),
        }
    }

    fn at_stage_end(&self) -> bool {
        matches!(
            self.peek().map(|t| &t.kind),
            None | Some(TokenKind::Pipe | TokenKind::Semicolon | TokenKind::RParen)
        )
    }

    fn parse_ident(&mut self, expected: &str) -> Result<Ident, ParseError> {
        let Some(tok) = self.peek().cloned() else {
            return Err(ParseError::unexpected_eof(
                self.src,
                self.eof_span(),
                expected,
            ));
        };
        let kind = match &tok.kind {
            TokenKind::Word(_) => IdentKind::Unquoted,
            TokenKind::QuotedIdent(_) => IdentKind::DoubleQuoted,
            TokenKind::BacktickIdent(_) => IdentKind::BacktickQuoted,
            _ => {
                return Err(ParseError::unexpected_token(
                    self.src,
                    tok.span,
                    expected,
                    format!("`{}`", tok.kind.display_text()),
                    None,
                ));
            }
        };
        self.next();
        Ok(Ident {
            raw: tok.kind.display_text().to_string(),
            kind,
            span: tok.span,
        })
    }

    fn parse_qualified_ident(&mut self, expected: &str) -> Result<Vec<Ident>, ParseError> {
        let mut parts = vec![self.parse_ident(expected)?];
        while matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Dot)) {
            self.next();
            parts.push(self.parse_ident(expected)?);
        }
        Ok(parts)
    }

    fn parse_ident_list(&mut self, expected: &str) -> Result<Vec<Ident>, ParseError> {
        let mut cols = Vec::new();
        loop {
            cols.push(self.parse_ident(expected)?);
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Comma)) {
                self.next();
                if self.at_stage_end() {
                    break;
                }
            } else {
                break;
            }
        }
        Ok(cols)
    }

    fn parse_set_assignments(&mut self) -> Result<Vec<SetAssignment>, ParseError> {
        let mut assignments = Vec::new();
        loop {
            let column = self.parse_ident("column name in SET")?;
            self.expect_kind(&TokenKind::Eq, "`=`")?;
            let value = self.parse_expr_until(|p| {
                p.at_stage_end() || matches!(p.peek().map(|t| &t.kind), Some(TokenKind::Comma))
            })?;
            let span = column.span.merge(value.span);
            assignments.push(SetAssignment {
                column,
                value,
                span,
            });
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Comma)) {
                self.next();
                if self.at_stage_end() {
                    break;
                }
            } else {
                break;
            }
        }
        Ok(assignments)
    }

    fn parse_rename_items(&mut self) -> Result<Vec<RenameItem>, ParseError> {
        let mut renames = Vec::new();
        loop {
            let old_name = self.parse_ident("existing column name in RENAME")?;
            let _ = self.consume_keyword("AS");
            let new_name = self.parse_ident("new column name in RENAME")?;
            let span = old_name.span.merge(new_name.span);
            renames.push(RenameItem {
                old_name,
                new_name,
                span,
            });
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Comma)) {
                self.next();
                if self.at_stage_end() {
                    break;
                }
            } else {
                break;
            }
        }
        Ok(renames)
    }

    fn parse_select_items(&mut self, stop_at_group: bool) -> Result<Vec<SelectItem>, ParseError> {
        let mut items = Vec::new();
        loop {
            let item = self.parse_select_item(stop_at_group)?;
            items.push(item);
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Comma)) {
                self.next();
                if self.at_stage_end() || (stop_at_group && self.peek_is_keyword("GROUP")) {
                    break;
                }
            } else {
                break;
            }
        }
        Ok(items)
    }

    fn parse_select_item(&mut self, stop_at_group: bool) -> Result<SelectItem, ParseError> {
        let raw_expr = self.parse_expr_until(|p| {
            p.at_stage_end()
                || matches!(p.peek().map(|t| &t.kind), Some(TokenKind::Comma))
                || (stop_at_group && p.peek_is_keyword("GROUP"))
        })?;
        Ok(split_select_alias(raw_expr))
    }

    fn parse_order_by_items(&mut self) -> Result<Vec<OrderByItem>, ParseError> {
        let mut items = Vec::new();
        loop {
            let raw_expr = self.parse_expr_until(|p| {
                p.at_stage_end() || matches!(p.peek().map(|t| &t.kind), Some(TokenKind::Comma))
            })?;
            items.push(split_order_by_modifiers(raw_expr));
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Comma)) {
                self.next();
                if self.at_stage_end() {
                    break;
                }
            } else {
                break;
            }
        }
        Ok(items)
    }

    fn try_parse_join_prefix(&mut self) -> Option<(JoinKind, Span)> {
        let first = self.peek()?.clone();
        let TokenKind::Word(w) = &first.kind else {
            return None;
        };
        match w.to_ascii_uppercase().as_str() {
            "JOIN" => {
                self.next();
                Some((JoinKind::Inner, first.span))
            }
            "INNER" if self.peek_nth_is_keyword(1, "JOIN") => {
                self.next();
                self.next();
                Some((JoinKind::Inner, first.span))
            }
            "CROSS" if self.peek_nth_is_keyword(1, "JOIN") => {
                self.next();
                self.next();
                Some((JoinKind::Cross, first.span))
            }
            "LEFT" => {
                if self.peek_nth_is_keyword(1, "OUTER") && self.peek_nth_is_keyword(2, "JOIN") {
                    self.next();
                    self.next();
                    self.next();
                    Some((JoinKind::Left, first.span))
                } else if self.peek_nth_is_keyword(1, "SEMI") && self.peek_nth_is_keyword(2, "JOIN")
                {
                    self.next();
                    self.next();
                    self.next();
                    Some((JoinKind::LeftSemi, first.span))
                } else if self.peek_nth_is_keyword(1, "ANTI") && self.peek_nth_is_keyword(2, "JOIN")
                {
                    self.next();
                    self.next();
                    self.next();
                    Some((JoinKind::LeftAnti, first.span))
                } else if self.peek_nth_is_keyword(1, "JOIN") {
                    self.next();
                    self.next();
                    Some((JoinKind::Left, first.span))
                } else {
                    None
                }
            }
            "RIGHT" => {
                if self.peek_nth_is_keyword(1, "OUTER") && self.peek_nth_is_keyword(2, "JOIN") {
                    self.next();
                    self.next();
                    self.next();
                    Some((JoinKind::Right, first.span))
                } else if self.peek_nth_is_keyword(1, "JOIN") {
                    self.next();
                    self.next();
                    Some((JoinKind::Right, first.span))
                } else {
                    None
                }
            }
            "FULL" => {
                if self.peek_nth_is_keyword(1, "OUTER") && self.peek_nth_is_keyword(2, "JOIN") {
                    self.next();
                    self.next();
                    self.next();
                    Some((JoinKind::Full, first.span))
                } else if self.peek_nth_is_keyword(1, "JOIN") {
                    self.next();
                    self.next();
                    Some((JoinKind::Full, first.span))
                } else {
                    None
                }
            }
            "SEMI" if self.peek_nth_is_keyword(1, "JOIN") => {
                self.next();
                self.next();
                Some((JoinKind::LeftSemi, first.span))
            }
            "ANTI" if self.peek_nth_is_keyword(1, "JOIN") => {
                self.next();
                self.next();
                Some((JoinKind::LeftAnti, first.span))
            }
            "NATURAL" => {
                if self.peek_nth_is_keyword(1, "JOIN") {
                    self.next();
                    self.next();
                    Some((JoinKind::Natural, first.span))
                } else if self.peek_nth_is_keyword(1, "LEFT") && self.peek_nth_is_keyword(2, "JOIN")
                {
                    self.next();
                    self.next();
                    self.next();
                    Some((JoinKind::NaturalLeft, first.span))
                } else if self.peek_nth_is_keyword(1, "RIGHT")
                    && self.peek_nth_is_keyword(2, "JOIN")
                {
                    self.next();
                    self.next();
                    self.next();
                    Some((JoinKind::NaturalRight, first.span))
                } else if self.peek_nth_is_keyword(1, "FULL") && self.peek_nth_is_keyword(2, "JOIN")
                {
                    self.next();
                    self.next();
                    self.next();
                    Some((JoinKind::NaturalFull, first.span))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn parse_optional_join_condition(
        &mut self,
        is_pipe_join: bool,
    ) -> Result<Option<JoinCondition>, ParseError> {
        if self.consume_keyword("ON").is_some() {
            let expr = self.parse_expr_until(|p| {
                p.at_stage_end() || (!is_pipe_join && p.peek_is_join_keyword())
            })?;
            Ok(Some(JoinCondition::On(expr)))
        } else if self.consume_keyword("USING").is_some() {
            self.expect_kind(&TokenKind::LParen, "`(`")?;
            let cols = self.parse_ident_list("column name in USING")?;
            self.expect_kind(&TokenKind::RParen, "`)`")?;
            Ok(Some(JoinCondition::Using(cols)))
        } else {
            Ok(None)
        }
    }

    fn peek_is_join_keyword(&self) -> bool {
        let Some(TokenKind::Word(w)) = self.peek().map(|t| &t.kind) else {
            return false;
        };
        matches!(
            w.to_ascii_uppercase().as_str(),
            "JOIN" | "INNER" | "LEFT" | "RIGHT" | "FULL" | "CROSS" | "NATURAL" | "SEMI" | "ANTI"
        )
    }

    fn parse_set_op_kind(&mut self) -> Result<(SetOpKind, Span), ParseError> {
        let Some(tok) = self.next().cloned() else {
            return self.unexpected_here("`UNION`, `INTERSECT`, or `EXCEPT`");
        };
        let TokenKind::Word(w) = &tok.kind else {
            return Err(ParseError::unexpected_token(
                self.src,
                tok.span,
                "`UNION`, `INTERSECT`, or `EXCEPT`",
                format!("`{}`", tok.kind.display_text()),
                None,
            ));
        };
        let op = match w.to_ascii_uppercase().as_str() {
            "UNION" => SetOpKind::Union,
            "INTERSECT" => SetOpKind::Intersect,
            "EXCEPT" => SetOpKind::Except,
            _ => {
                return Err(ParseError::unexpected_token(
                    self.src,
                    tok.span,
                    "`UNION`, `INTERSECT`, or `EXCEPT`",
                    format!("`{w}`"),
                    None,
                ));
            }
        };
        Ok((op, tok.span))
    }

    fn parse_set_op_queries(&mut self) -> Result<Vec<Query>, ParseError> {
        let mut queries = Vec::new();
        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LParen)) {
            loop {
                self.expect_kind(&TokenKind::LParen, "`(`")?;
                let q = self.parse_query_inner(false)?;
                self.expect_kind(&TokenKind::RParen, "`)`")?;
                queries.push(q);
                if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Comma)) {
                    self.next();
                } else {
                    break;
                }
            }
        } else {
            let q = self.parse_query_inner(true)?;
            queries.push(q);
        }
        Ok(queries)
    }

    fn parse_comma_expr_list_until_rparen(&mut self) -> Result<Vec<SqlExpr>, ParseError> {
        let mut list = Vec::new();
        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::RParen)) {
            return Ok(list);
        }
        loop {
            let expr = self.parse_expr_until(|p| {
                matches!(
                    p.peek().map(|t| &t.kind),
                    Some(TokenKind::Comma | TokenKind::RParen)
                )
            })?;
            list.push(expr);
            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Comma)) {
                self.next();
            } else {
                break;
            }
        }
        Ok(list)
    }

    fn parse_expr_until<F>(&mut self, mut stop: F) -> Result<SqlExpr, ParseError>
    where
        F: FnMut(&Self) -> bool,
    {
        let mut parts = Vec::new();
        let mut bracket_depth: usize = 0;

        loop {
            if bracket_depth == 0 && stop(self) {
                break;
            }
            let Some(tok) = self.peek().cloned() else {
                break;
            };
            match &tok.kind {
                TokenKind::LParen => {
                    let open_span = self.next().map(|t| t.span).unwrap_or(tok.span);
                    if self.looks_like_subquery_start() {
                        let sub = self.parse_query_inner(false)?;
                        let close_span = self.expect_kind(&TokenKind::RParen, "`)`")?;
                        parts.push(ExprPart::Subquery(
                            Box::new(sub),
                            open_span.merge(close_span),
                        ));
                    } else {
                        let inner = self.parse_expr_until_rparen_allow_empty()?;
                        let close_span = self.expect_kind(&TokenKind::RParen, "`)`")?;
                        parts.push(ExprPart::Paren(
                            Box::new(inner),
                            open_span.merge(close_span),
                        ));
                    }
                }
                TokenKind::RParen => {
                    if bracket_depth == 0 {
                        break;
                    }
                    self.next();
                    parts.push(ExprPart::Token(ExprToken {
                        kind: ExprTokenKind::Operator,
                        text: ")".to_string(),
                        span: tok.span,
                    }));
                }
                TokenKind::LBracket => {
                    bracket_depth += 1;
                    self.next();
                    parts.push(ExprPart::Token(ExprToken {
                        kind: ExprTokenKind::LBracket,
                        text: "[".to_string(),
                        span: tok.span,
                    }));
                }
                TokenKind::RBracket => {
                    bracket_depth = bracket_depth.saturating_sub(1);
                    self.next();
                    parts.push(ExprPart::Token(ExprToken {
                        kind: ExprTokenKind::RBracket,
                        text: "]".to_string(),
                        span: tok.span,
                    }));
                }
                _ => {
                    self.next();
                    parts.push(ExprPart::Token(token_to_expr_token(&tok)));
                }
            }
        }

        if parts.is_empty() {
            return self.unexpected_here("SQL expression");
        }

        let start = parts
            .first()
            .map(|p| p.span())
            .unwrap_or_else(|| self.eof_span());
        let end = parts.last().map(|p| p.span()).unwrap_or(start);
        Ok(SqlExpr {
            parts,
            span: start.merge(end),
        })
    }

    fn parse_expr_until_rparen_allow_empty(&mut self) -> Result<SqlExpr, ParseError> {
        if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::RParen)) {
            let span = self
                .peek()
                .map(|t| t.span)
                .unwrap_or_else(|| self.eof_span());
            return Ok(SqlExpr {
                parts: Vec::new(),
                span,
            });
        }
        self.parse_expr_until(|p| matches!(p.peek().map(|t| &t.kind), Some(TokenKind::RParen)))
    }

    fn looks_like_subquery_start(&self) -> bool {
        let Some(tok) = self.peek() else {
            return false;
        };
        match &tok.kind {
            TokenKind::Word(w) => {
                w.eq_ignore_ascii_case("SELECT")
                    || w.eq_ignore_ascii_case("FROM")
                    || w.eq_ignore_ascii_case("WITH")
                    || w.eq_ignore_ascii_case("VALUES")
            }
            _ => false,
        }
    }
}

fn token_to_expr_token(tok: &Token) -> ExprToken {
    let kind = match &tok.kind {
        TokenKind::Word(_) => ExprTokenKind::Word,
        TokenKind::QuotedIdent(_) => ExprTokenKind::QuotedIdent,
        TokenKind::BacktickIdent(_) => ExprTokenKind::BacktickIdent,
        TokenKind::StringLit(_) => ExprTokenKind::StringLit,
        TokenKind::NumberLit(_) => ExprTokenKind::NumberLit,
        TokenKind::Operator(_) => ExprTokenKind::Operator,
        TokenKind::Comma => ExprTokenKind::Comma,
        TokenKind::Dot => ExprTokenKind::Dot,
        TokenKind::Star => ExprTokenKind::Star,
        TokenKind::Eq => ExprTokenKind::Eq,
        TokenKind::Semicolon => ExprTokenKind::Semicolon,
        TokenKind::LBracket => ExprTokenKind::LBracket,
        TokenKind::RBracket => ExprTokenKind::RBracket,
        TokenKind::Pipe
        | TokenKind::LParen
        | TokenKind::RParen
        | TokenKind::LineComment(_)
        | TokenKind::BlockComment(_) => ExprTokenKind::Operator,
    };
    ExprToken {
        kind,
        text: tok.kind.display_text().to_string(),
        span: tok.span,
    }
}

fn is_table_alias_terminator(word: &str) -> bool {
    matches!(
        word.to_ascii_uppercase().as_str(),
        "JOIN"
            | "INNER"
            | "LEFT"
            | "RIGHT"
            | "FULL"
            | "CROSS"
            | "NATURAL"
            | "SEMI"
            | "ANTI"
            | "ON"
            | "USING"
            | "WHERE"
            | "GROUP"
            | "HAVING"
            | "ORDER"
            | "LIMIT"
            | "OFFSET"
            | "UNION"
            | "INTERSECT"
            | "EXCEPT"
            | "WINDOW"
            | "QUALIFY"
            | "TABLESAMPLE"
            | "SET"
            | "VALUES"
    )
}

fn is_non_implicit_alias_keyword(word: &str) -> bool {
    matches!(
        word.to_ascii_uppercase().as_str(),
        "AS" | "END"
            | "NULL"
            | "TRUE"
            | "FALSE"
            | "AND"
            | "OR"
            | "NOT"
            | "IS"
            | "IN"
            | "BETWEEN"
            | "LIKE"
            | "ILIKE"
            | "SIMILAR"
            | "ESCAPE"
            | "CASE"
            | "WHEN"
            | "THEN"
            | "ELSE"
            | "ASC"
            | "DESC"
            | "NULLS"
            | "FIRST"
            | "LAST"
            | "OVER"
            | "FILTER"
            | "DISTINCT"
            | "ALL"
            | "ANY"
            | "SOME"
            | "EXISTS"
            | "UNKNOWN"
            | "CURRENT_DATE"
            | "CURRENT_TIME"
            | "CURRENT_TIMESTAMP"
            | "LOCALTIME"
            | "LOCALTIMESTAMP"
            | "ROW"
            | "ROWS"
            | "RANGE"
            | "GROUPS"
            | "UNBOUNDED"
            | "PRECEDING"
            | "FOLLOWING"
    )
}

fn part_to_ident(part: &ExprPart) -> Option<Ident> {
    let ExprPart::Token(tok) = part else {
        return None;
    };
    let kind = match tok.kind {
        ExprTokenKind::Word => IdentKind::Unquoted,
        ExprTokenKind::QuotedIdent => IdentKind::DoubleQuoted,
        ExprTokenKind::BacktickIdent => IdentKind::BacktickQuoted,
        _ => return None,
    };
    Some(Ident {
        raw: tok.text.clone(),
        kind,
        span: tok.span,
    })
}

fn split_select_alias(mut expr: SqlExpr) -> SelectItem {
    let full_span = expr.span;
    let len = expr.parts.len();

    // Case 1: `... AS <ident>`
    if len >= 3 {
        let is_as = matches!(
            &expr.parts[len - 2],
            ExprPart::Token(t) if t.kind == ExprTokenKind::Word && t.text.eq_ignore_ascii_case("AS")
        );
        if is_as {
            if let Some(alias) = part_to_ident(&expr.parts[len - 1]) {
                expr.parts.truncate(len - 2);
                if let (Some(first), Some(last)) = (expr.parts.first(), expr.parts.last()) {
                    expr.span = first.span().merge(last.span());
                }
                return SelectItem {
                    expr,
                    alias: Some(alias),
                    span: full_span,
                };
            }
        }
    }

    // Case 2: `<complete expr> <ident>` (implicit alias, e.g. `COUNT(*) cnt`)
    if len >= 2 {
        if let Some(alias) = part_to_ident(&expr.parts[len - 1]) {
            let allow_implicit = match alias.kind {
                IdentKind::DoubleQuoted | IdentKind::BacktickQuoted => true,
                IdentKind::Unquoted => !is_non_implicit_alias_keyword(&alias.raw),
            };
            let prev_completes_expr = matches!(
                &expr.parts[len - 2],
                ExprPart::Paren(_, _)
                    | ExprPart::Subquery(_, _)
                    | ExprPart::Token(ExprToken {
                        kind: ExprTokenKind::Word
                            | ExprTokenKind::QuotedIdent
                            | ExprTokenKind::BacktickIdent
                            | ExprTokenKind::StringLit
                            | ExprTokenKind::NumberLit
                            | ExprTokenKind::Star
                            | ExprTokenKind::RBracket,
                        ..
                    })
            );
            // Avoid splitting `NOT x` or `CAST ...` or `INTERVAL '1' DAY` or `DISTINCT x`
            let prev_is_prefix_kw = matches!(
                &expr.parts[len - 2],
                ExprPart::Token(t) if t.kind == ExprTokenKind::Word && matches!(
                    t.text.to_ascii_uppercase().as_str(),
                    "NOT" | "DISTINCT" | "ALL" | "ANY" | "SOME" | "AND" | "OR" | "IN" | "IS" | "LIKE" | "ILIKE" | "BETWEEN" | "CASE" | "WHEN" | "THEN" | "ELSE" | "FROM" | "SELECT" | "INTERVAL" | "AT" | "TIME" | "ZONE"
                )
            );
            // Also avoid splitting `INTERVAL '1 day'` style `STRINGLIT WORD` when preceded by INTERVAL
            let is_interval_unit = len >= 3
                && matches!(
                    &expr.parts[len - 3],
                    ExprPart::Token(t) if t.kind == ExprTokenKind::Word && t.text.eq_ignore_ascii_case("INTERVAL")
                );

            if allow_implicit && prev_completes_expr && !prev_is_prefix_kw && !is_interval_unit {
                expr.parts.truncate(len - 1);
                if let (Some(first), Some(last)) = (expr.parts.first(), expr.parts.last()) {
                    expr.span = first.span().merge(last.span());
                }
                return SelectItem {
                    expr,
                    alias: Some(alias),
                    span: full_span,
                };
            }
        }
    }

    SelectItem {
        expr,
        alias: None,
        span: full_span,
    }
}

fn split_order_by_modifiers(mut expr: SqlExpr) -> OrderByItem {
    let full_span = expr.span;
    let mut nulls = None;
    let mut direction = None;

    // Check trailing `NULLS FIRST` / `NULLS LAST`
    if expr.parts.len() >= 3 {
        let n = expr.parts.len();
        let is_nulls = matches!(
            &expr.parts[n - 2],
            ExprPart::Token(t) if t.kind == ExprTokenKind::Word && t.text.eq_ignore_ascii_case("NULLS")
        );
        if is_nulls {
            if let ExprPart::Token(t) = &expr.parts[n - 1] {
                if t.kind == ExprTokenKind::Word && t.text.eq_ignore_ascii_case("FIRST") {
                    nulls = Some(NullsOrder::First);
                    expr.parts.truncate(n - 2);
                } else if t.kind == ExprTokenKind::Word && t.text.eq_ignore_ascii_case("LAST") {
                    nulls = Some(NullsOrder::Last);
                    expr.parts.truncate(n - 2);
                }
            }
        }
    }

    // Check trailing `ASC` / `DESC`
    if expr.parts.len() >= 2 {
        let n = expr.parts.len();
        if let ExprPart::Token(t) = &expr.parts[n - 1] {
            if t.kind == ExprTokenKind::Word && t.text.eq_ignore_ascii_case("ASC") {
                direction = Some(SortDirection::Asc);
                expr.parts.truncate(n - 1);
            } else if t.kind == ExprTokenKind::Word && t.text.eq_ignore_ascii_case("DESC") {
                direction = Some(SortDirection::Desc);
                expr.parts.truncate(n - 1);
            }
        }
    }

    if let (Some(first), Some(last)) = (expr.parts.first(), expr.parts.last()) {
        expr.span = first.span().merge(last.span());
    }

    OrderByItem {
        expr,
        direction,
        nulls,
        span: full_span,
    }
}
