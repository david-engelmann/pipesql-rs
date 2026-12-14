//! Typed AST definitions for SQL Pipe Syntax.

use miette::SourceSpan;
use serde::{Deserialize, Serialize};

/// Source Pipe SQL dialect rules (`Databricks` vs `GoogleSql`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PipeDialect {
    #[default]
    Databricks,
    GoogleSql,
}

impl PipeDialect {
    pub fn as_str(self) -> &'static str {
        match self {
            PipeDialect::Databricks => "databricks",
            PipeDialect::GoogleSql => "googlesql",
        }
    }
}

/// Target SQL dialect for lowering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dialect {
    Ansi,
    DataFusion,
    DuckDb,
}

/// 1-based source position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

/// Byte offset and line/column source span.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub start_pos: Position,
    pub end_pos: Position,
}

impl Span {
    pub fn new(start: usize, end: usize, start_pos: Position, end_pos: Position) -> Self {
        Self {
            start,
            end,
            start_pos,
            end_pos,
        }
    }

    pub fn merge(self, other: Self) -> Self {
        if self.start <= other.start {
            Self {
                start: self.start,
                end: self.end.max(other.end),
                start_pos: self.start_pos,
                end_pos: if other.end >= self.end {
                    other.end_pos
                } else {
                    self.end_pos
                },
            }
        } else {
            other.merge(self)
        }
    }

    pub fn to_source_span(self) -> SourceSpan {
        let len = self.end.saturating_sub(self.start).max(1);
        SourceSpan::from((self.start, len))
    }
}

/// Identifier quoting style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IdentKind {
    Unquoted,
    DoubleQuoted,
    BacktickQuoted,
}

/// Spanned SQL identifier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ident {
    pub raw: String,
    pub kind: IdentKind,
    pub span: Span,
}

impl Ident {
    /// Unquoted identifier name.
    pub fn unquoted_name(&self) -> String {
        match self.kind {
            IdentKind::Unquoted => self.raw.clone(),
            IdentKind::DoubleQuoted => {
                let inner = self
                    .raw
                    .strip_prefix('"')
                    .and_then(|s| s.strip_suffix('"'))
                    .unwrap_or(&self.raw);
                inner.replace("\"\"", "\"")
            }
            IdentKind::BacktickQuoted => {
                let inner = self
                    .raw
                    .strip_prefix('`')
                    .and_then(|s| s.strip_suffix('`'))
                    .unwrap_or(&self.raw);
                inner.replace("``", "`")
            }
        }
    }

    /// Render the identifier for Pipe SQL formatting (preserving original quoting).
    pub fn format_pipe(&self) -> String {
        self.raw.clone()
    }

    /// Render the identifier for a lowered SQL dialect.
    pub fn render(&self, _dialect: Dialect) -> String {
        match self.kind {
            IdentKind::Unquoted | IdentKind::DoubleQuoted => self.raw.clone(),
            IdentKind::BacktickQuoted => {
                let unquoted = self.unquoted_name();
                format!("\"{}\"", unquoted.replace('"', "\"\""))
            }
        }
    }
}

/// Token kind preserved inside raw SQL expressions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExprTokenKind {
    Word,
    QuotedIdent,
    BacktickIdent,
    StringLit,
    NumberLit,
    Operator,
    Comma,
    Dot,
    Star,
    Eq,
    Semicolon,
    LBracket,
    RBracket,
}

/// Spanned expression token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExprToken {
    pub kind: ExprTokenKind,
    pub text: String,
    pub span: Span,
}

/// Element inside a SQL expression tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExprPart {
    Token(ExprToken),
    Paren(Box<SqlExpr>, Span),
    Subquery(Box<Query>, Span),
}

impl ExprPart {
    pub fn span(&self) -> Span {
        match self {
            ExprPart::Token(t) => t.span,
            ExprPart::Paren(_, s) | ExprPart::Subquery(_, s) => *s,
        }
    }
}

/// Structured SQL expression preserving tokens, parenthesized groups, and nested subqueries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SqlExpr {
    pub parts: Vec<ExprPart>,
    pub span: Span,
}

/// Top-level or nested Pipe SQL query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Query {
    pub leading_comments: Vec<String>,
    pub with_recursive: bool,
    pub ctes: Vec<Cte>,
    pub base: QueryBase,
    pub stages: Vec<PipeStage>,
    pub trailing_semicolon: bool,
    #[serde(default)]
    pub trailing_comments: Vec<String>,
    pub span: Span,
}

/// Common Table Expression (`WITH name [(cols)] AS (...)`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cte {
    pub name: Ident,
    pub columns: Vec<Ident>,
    pub query: Box<Query>,
    pub span: Span,
}

/// Initial relation / query before the first `|>` pipe stage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum QueryBase {
    From(FromClause),
    Select(SqlExpr),
    Subquery {
        query: Box<Query>,
        alias: Option<Ident>,
        span: Span,
    },
    Values(SqlExpr),
}

impl QueryBase {
    pub fn span(&self) -> Span {
        match self {
            QueryBase::From(f) => f.span,
            QueryBase::Select(e) | QueryBase::Values(e) => e.span,
            QueryBase::Subquery { span, .. } => *span,
        }
    }
}

/// Leading `FROM <source> [AS alias] [joins...]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FromClause {
    pub source: TableSource,
    pub alias: Option<Ident>,
    pub joins: Vec<InlineJoin>,
    pub span: Span,
}

/// Table reference, parenthesized subquery, or table-valued function.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TableSource {
    Table {
        parts: Vec<Ident>,
        span: Span,
    },
    Subquery {
        query: Box<Query>,
        span: Span,
    },
    Function {
        name: Vec<Ident>,
        args: Vec<SqlExpr>,
        span: Span,
    },
}

impl TableSource {
    pub fn span(&self) -> Span {
        match self {
            TableSource::Table { span, .. }
            | TableSource::Subquery { span, .. }
            | TableSource::Function { span, .. } => *span,
        }
    }
}

/// Inline join directly attached to a leading `FROM` clause.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineJoin {
    pub kind: JoinKind,
    pub target: TableSource,
    pub alias: Option<Ident>,
    pub condition: Option<JoinCondition>,
    pub span: Span,
}

/// Projected expression with optional output alias.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectItem {
    pub expr: SqlExpr,
    pub alias: Option<Ident>,
    pub span: Span,
}

/// Column assignment in `|> SET col = expr`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetAssignment {
    pub column: Ident,
    pub value: SqlExpr,
    pub span: Span,
}

/// Column rename pair in `|> RENAME old [AS] new`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenameItem {
    pub old_name: Ident,
    pub new_name: Ident,
    pub span: Span,
}

/// Sort direction in `|> ORDER BY`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortDirection {
    Asc,
    Desc,
}

/// Null ordering in `|> ORDER BY`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NullsOrder {
    First,
    Last,
}

/// Sort item in `|> ORDER BY`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderByItem {
    pub expr: SqlExpr,
    pub direction: Option<SortDirection>,
    pub nulls: Option<NullsOrder>,
    pub span: Span,
}

/// Join variants supported in `FROM` and `|> JOIN`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JoinKind {
    Inner,
    Left,
    Right,
    Full,
    Cross,
    LeftSemi,
    LeftAnti,
    Natural,
    NaturalLeft,
    NaturalRight,
    NaturalFull,
}

/// Join predicate or `USING` column list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum JoinCondition {
    On(SqlExpr),
    Using(Vec<Ident>),
}

/// Set operation kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SetOpKind {
    Union,
    Intersect,
    Except,
}

/// Set operation duplicate quantifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SetQuantifier {
    Default,
    Distinct,
    All,
}

/// Value entry in `|> PIVOT (... FOR col IN (v1 [AS alias1], ...))`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotValue {
    pub expr: SqlExpr,
    pub alias: Option<Ident>,
    pub span: Span,
}

/// Column entry in `|> UNPIVOT (val FOR name IN (c1 [AS alias1], ...))`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnpivotColumn {
    pub column: Ident,
    pub alias: Option<Ident>,
    pub span: Span,
}

/// Sample unit in `|> TABLESAMPLE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SampleUnit {
    Percent,
    Rows,
}

/// A single `|> <operator>` stage with preserved comments and span.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipeStage {
    pub comments: Vec<String>,
    pub op: PipeOp,
    pub span: Span,
}

/// All 16 core Pipe SQL operators.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PipeOp {
    Where {
        predicate: SqlExpr,
    },
    Select {
        distinct: bool,
        items: Vec<SelectItem>,
    },
    Extend {
        items: Vec<SelectItem>,
    },
    Set {
        assignments: Vec<SetAssignment>,
    },
    Drop {
        columns: Vec<Ident>,
    },
    Rename {
        renames: Vec<RenameItem>,
    },
    As {
        alias: Ident,
    },
    Aggregate {
        items: Vec<SelectItem>,
        group_by: Vec<SelectItem>,
    },
    OrderBy {
        items: Vec<OrderByItem>,
    },
    Limit {
        count: Option<SqlExpr>,
        offset: Option<SqlExpr>,
    },
    Distinct,
    Join {
        kind: JoinKind,
        target: TableSource,
        alias: Option<Ident>,
        condition: Option<JoinCondition>,
    },
    SetOp {
        op: SetOpKind,
        quantifier: SetQuantifier,
        by_name: bool,
        queries: Vec<Query>,
    },
    Window {
        items: Vec<SelectItem>,
    },
    TableSample {
        method: Option<Ident>,
        amount: SqlExpr,
        unit: SampleUnit,
        repeatable: Option<SqlExpr>,
    },
    Call {
        function: Vec<Ident>,
        args: Vec<SqlExpr>,
        alias: Option<Ident>,
    },
    Pivot {
        aggregates: Vec<SelectItem>,
        for_column: Ident,
        values: Vec<PivotValue>,
    },
    Unpivot {
        include_nulls: bool,
        value_column: Ident,
        name_column: Ident,
        columns: Vec<UnpivotColumn>,
    },
}

impl PipeOp {
    /// Canonical operator name for diagnostics and `explain` output.
    pub fn name(&self) -> &'static str {
        match self {
            PipeOp::Where { .. } => "WHERE",
            PipeOp::Select { .. } => "SELECT",
            PipeOp::Extend { .. } => "EXTEND",
            PipeOp::Set { .. } => "SET",
            PipeOp::Drop { .. } => "DROP",
            PipeOp::Rename { .. } => "RENAME",
            PipeOp::As { .. } => "AS",
            PipeOp::Aggregate { .. } => "AGGREGATE",
            PipeOp::OrderBy { .. } => "ORDER BY",
            PipeOp::Limit { .. } => "LIMIT",
            PipeOp::Distinct => "DISTINCT",
            PipeOp::Join { .. } => "JOIN",
            PipeOp::SetOp { op, .. } => match op {
                SetOpKind::Union => "UNION",
                SetOpKind::Intersect => "INTERSECT",
                SetOpKind::Except => "EXCEPT",
            },
            PipeOp::Window { .. } => "WINDOW",
            PipeOp::TableSample { .. } => "TABLESAMPLE",
            PipeOp::Call { .. } => "CALL",
            PipeOp::Pivot { .. } => "PIVOT",
            PipeOp::Unpivot { .. } => "UNPIVOT",
        }
    }
}
