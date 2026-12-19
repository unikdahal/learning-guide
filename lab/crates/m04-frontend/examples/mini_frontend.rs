//! Article: "Lab: a SQL-to-logical-plan front end" (the whole program is the lab).
//! A small but complete query front end: sqlparser-rs parses the text, a binder resolves every
//! name against a catalog and types every expression, and a planner emits a typed logical plan.
//! For each query it also prints DataFusion's analyzed plan, so the two front ends can be compared.
//! Run: cargo run -p m04-frontend --example mini_frontend
//! Test: cargo test -p m04-frontend --example mini_frontend
use std::collections::BTreeMap;
use std::fmt;

use datafusion::sql::sqlparser::ast::{
    self as ast, BinaryOperator, FunctionArg, FunctionArgExpr, FunctionArguments, GroupByExpr,
    JoinConstraint, JoinOperator, LimitClause, OrderByKind, SelectItem,
    SelectItemQualifiedWildcardKind, SetExpr, Statement, TableFactor, UnaryOperator, Value,
};
use datafusion::sql::sqlparser::dialect::GenericDialect;
use datafusion::sql::sqlparser::parser::Parser;

// ---------------------------------------------------------------- types and the catalog

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataType {
    Int64,
    Float64,
    Utf8,
    Boolean,
    /// The type of a bare NULL literal, before it meets another type.
    Null,
}

impl fmt::Display for DataType {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

/// One column of a schema. `qualifier` is the table or alias it can be referred to by.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub qualifier: Option<String>,
    pub name: String,
    pub ty: DataType,
    pub nullable: bool,
}

impl Field {
    fn qualified_name(&self) -> String {
        match &self.qualifier {
            Some(q) => format!("{q}.{}", self.name),
            None => self.name.clone(),
        }
    }
}

/// Table name to columns: (name, type, nullable).
pub type Catalog = BTreeMap<&'static str, Vec<(&'static str, DataType, bool)>>;

pub fn demo_catalog() -> Catalog {
    use DataType::*;
    BTreeMap::from([
        (
            "customers",
            vec![
                ("id", Int64, false),
                ("name", Utf8, false),
                ("region", Utf8, false),
            ],
        ),
        (
            "orders",
            vec![
                ("id", Int64, false),
                ("customer_id", Int64, true),
                ("amount", Int64, false),
            ],
        ),
    ])
}

// ---------------------------------------------------------------- bound expressions

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Plus,
    Minus,
    Multiply,
    Divide,
    Eq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    And,
    Or,
}

impl Op {
    fn symbol(self) -> &'static str {
        use Op::*;
        match self {
            Plus => "+",
            Minus => "-",
            Multiply => "*",
            Divide => "/",
            Eq => "=",
            NotEq => "<>",
            Lt => "<",
            LtEq => "<=",
            Gt => ">",
            GtEq => ">=",
            And => "AND",
            Or => "OR",
        }
    }
    fn precedence(self) -> u8 {
        use Op::*;
        match self {
            Or => 1,
            And => 2,
            Eq | NotEq | Lt | LtEq | Gt | GtEq => 3,
            Plus | Minus => 4,
            Multiply | Divide => 5,
        }
    }
    fn is_comparison(self) -> bool {
        self.precedence() == 3
    }
}

/// A bound expression: every column is resolved and every node knows its type.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Column(Field),
    Literal {
        text: String,
        ty: DataType,
    },
    Binary {
        left: Box<Expr>,
        op: Op,
        right: Box<Expr>,
        ty: DataType,
    },
    Not(Box<Expr>),
    Negative(Box<Expr>),
    IsNull {
        expr: Box<Expr>,
        negated: bool,
    },
    Cast {
        expr: Box<Expr>,
        ty: DataType,
    },
    /// An aggregate call. `arg` is None for count(*).
    Aggregate {
        func: &'static str,
        arg: Option<Box<Expr>>,
        ty: DataType,
    },
}

impl Expr {
    pub fn data_type(&self) -> DataType {
        match self {
            Expr::Column(f) => f.ty,
            Expr::Literal { ty, .. } | Expr::Binary { ty, .. } | Expr::Cast { ty, .. } => *ty,
            Expr::Aggregate { ty, .. } => *ty,
            Expr::Not(_) | Expr::IsNull { .. } => DataType::Boolean,
            Expr::Negative(e) => e.data_type(),
        }
    }

    pub fn nullable(&self) -> bool {
        match self {
            Expr::Column(f) => f.nullable,
            Expr::Literal { ty, .. } => *ty == DataType::Null,
            Expr::Binary { left, right, .. } => left.nullable() || right.nullable(),
            Expr::Not(e) | Expr::Negative(e) | Expr::Cast { expr: e, .. } => e.nullable(),
            Expr::IsNull { .. } => false,
            // count never returns NULL; the others do over zero rows.
            Expr::Aggregate { func, .. } => *func != "count",
        }
    }

    fn contains_aggregate(&self) -> bool {
        match self {
            Expr::Aggregate { .. } => true,
            Expr::Column(_) | Expr::Literal { .. } => false,
            Expr::Binary { left, right, .. } => {
                left.contains_aggregate() || right.contains_aggregate()
            }
            Expr::Not(e)
            | Expr::Negative(e)
            | Expr::Cast { expr: e, .. }
            | Expr::IsNull { expr: e, .. } => e.contains_aggregate(),
        }
    }
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Expr::Column(c) => write!(f, "{}", c.qualified_name()),
            Expr::Literal { text, .. } => write!(f, "{text}"),
            Expr::Binary {
                left, op, right, ..
            } => {
                // Parenthesize a child only when its operator binds less tightly than ours.
                let side = |e: &Expr, f: &mut fmt::Formatter| match e {
                    Expr::Binary { op: inner, .. } if inner.precedence() < op.precedence() => {
                        write!(f, "({e})")
                    }
                    _ => write!(f, "{e}"),
                };
                side(left, f)?;
                write!(f, " {} ", op.symbol())?;
                side(right, f)
            }
            Expr::Not(e) => write!(f, "NOT {e}"),
            Expr::Negative(e) => write!(f, "-{e}"),
            Expr::IsNull { expr, negated } => {
                write!(f, "{expr} IS {}NULL", if *negated { "NOT " } else { "" })
            }
            Expr::Cast { expr, ty } => write!(f, "CAST({expr} AS {ty})"),
            Expr::Aggregate {
                func, arg: None, ..
            } => write!(f, "{func}(*)"),
            Expr::Aggregate {
                func, arg: Some(a), ..
            } => write!(f, "{func}({a})"),
        }
    }
}

// ---------------------------------------------------------------- the logical plan

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinKind {
    Inner,
    Left,
}

#[derive(Clone, Debug)]
pub enum Plan {
    TableScan {
        table: String,
        alias: Option<String>,
        schema: Vec<Field>,
    },
    Join {
        left: Box<Plan>,
        right: Box<Plan>,
        kind: JoinKind,
        on: Expr,
        schema: Vec<Field>,
    },
    Filter {
        input: Box<Plan>,
        predicate: Expr,
    },
    Aggregate {
        input: Box<Plan>,
        group_by: Vec<Expr>,
        aggregates: Vec<Expr>,
        schema: Vec<Field>,
    },
    Projection {
        input: Box<Plan>,
        exprs: Vec<(Expr, String)>,
        schema: Vec<Field>,
    },
    /// Sort keys: (expression, ascending).
    Sort {
        input: Box<Plan>,
        keys: Vec<(Expr, bool)>,
    },
    Limit {
        input: Box<Plan>,
        fetch: u64,
    },
}

impl Plan {
    pub fn schema(&self) -> &[Field] {
        match self {
            Plan::TableScan { schema, .. }
            | Plan::Join { schema, .. }
            | Plan::Aggregate { schema, .. }
            | Plan::Projection { schema, .. } => schema,
            Plan::Filter { input, .. } | Plan::Sort { input, .. } | Plan::Limit { input, .. } => {
                input.schema()
            }
        }
    }

    fn fmt_indent(&self, f: &mut fmt::Formatter, depth: usize) -> fmt::Result {
        let pad = "  ".repeat(depth);
        let list = |v: &[Expr]| {
            v.iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        match self {
            Plan::TableScan { table, alias, .. } => match alias {
                Some(a) => writeln!(f, "{pad}TableScan: {table} AS {a}"),
                None => writeln!(f, "{pad}TableScan: {table}"),
            },
            Plan::Join {
                left,
                right,
                kind,
                on,
                ..
            } => {
                writeln!(f, "{pad}{kind:?} Join: {on}")?;
                left.fmt_indent(f, depth + 1)?;
                right.fmt_indent(f, depth + 1)
            }
            Plan::Filter { input, predicate } => {
                writeln!(f, "{pad}Filter: {predicate}")?;
                input.fmt_indent(f, depth + 1)
            }
            Plan::Aggregate {
                input,
                group_by,
                aggregates,
                ..
            } => {
                writeln!(
                    f,
                    "{pad}Aggregate: groupBy=[{}], aggr=[{}]",
                    list(group_by),
                    list(aggregates)
                )?;
                input.fmt_indent(f, depth + 1)
            }
            Plan::Projection { input, exprs, .. } => {
                let items: Vec<String> = exprs
                    .iter()
                    .map(|(e, name)| match e {
                        Expr::Column(c) if &c.name == name => e.to_string(),
                        _ => format!("{e} AS {name}"),
                    })
                    .collect();
                writeln!(f, "{pad}Projection: {}", items.join(", "))?;
                input.fmt_indent(f, depth + 1)
            }
            Plan::Sort { input, keys } => {
                // The defaults DataFusion and PostgreSQL use: NULLs sort as if larger than any value.
                let keys: Vec<String> = keys
                    .iter()
                    .map(|(e, asc)| {
                        format!(
                            "{e} {}",
                            if *asc {
                                "ASC NULLS LAST"
                            } else {
                                "DESC NULLS FIRST"
                            }
                        )
                    })
                    .collect();
                writeln!(f, "{pad}Sort: {}", keys.join(", "))?;
                input.fmt_indent(f, depth + 1)
            }
            Plan::Limit { input, fetch } => {
                writeln!(f, "{pad}Limit: {fetch}")?;
                input.fmt_indent(f, depth + 1)
            }
        }
    }
}

impl fmt::Display for Plan {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.fmt_indent(f, 0)
    }
}

/// Prints a schema the way the lab shows it: `name Type [NOT NULL]`.
pub fn schema_string(schema: &[Field]) -> String {
    schema
        .iter()
        .map(|f| {
            format!(
                "{} {}{}",
                f.name,
                f.ty,
                if f.nullable { "" } else { " NOT NULL" }
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

// ---------------------------------------------------------------- the front end

pub struct Frontend {
    catalog: Catalog,
}

type Result<T> = std::result::Result<T, String>;

/// What part of the query an expression comes from. Aggregates are legal only in some.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Clause {
    Where,
    JoinOn,
    Select,
    GroupBy,
}

impl Clause {
    fn name(self) -> &'static str {
        match self {
            Clause::Where => "WHERE",
            Clause::JoinOn => "JOIN ... ON",
            Clause::Select => "SELECT",
            Clause::GroupBy => "GROUP BY",
        }
    }
}

impl Frontend {
    pub fn new(catalog: Catalog) -> Self {
        Frontend { catalog }
    }

    /// Text in, typed logical plan out. Each stage is one function call.
    pub fn plan_sql(&self, sql: &str) -> Result<Plan> {
        let statements =
            Parser::parse_sql(&GenericDialect {}, sql).map_err(|e| format!("parse error: {e}"))?;
        let [Statement::Query(query)] = statements.as_slice() else {
            return Err("expected exactly one SELECT statement".into());
        };
        self.plan_query(query)
    }

    fn plan_query(&self, query: &ast::Query) -> Result<Plan> {
        if query.with.is_some() {
            return Err("not supported in this front end: WITH".into());
        }
        let SetExpr::Select(select) = query.body.as_ref() else {
            return Err("not supported in this front end: UNION, VALUES and nested queries".into());
        };
        if select.distinct.is_some() {
            return Err("not supported in this front end: DISTINCT".into());
        }

        // 1. FROM: scans and joins. Their combined schema is the scope every name is looked up in.
        let mut plan = self.plan_from(&select.from)?;

        // 2. WHERE: a Boolean predicate over that scope, with no aggregates.
        if let Some(selection) = &select.selection {
            let predicate = self.bind(selection, plan.schema(), Clause::Where)?;
            expect_boolean(&predicate, "WHERE")?;
            plan = Plan::Filter {
                input: Box::new(plan),
                predicate,
            };
        }

        // 3. The SELECT list, bound against the same scope. `*` expands here, during binding.
        let mut items: Vec<(Expr, String)> = Vec::new();
        for item in &select.projection {
            match item {
                SelectItem::UnnamedExpr(e) => {
                    let bound = self.bind(e, plan.schema(), Clause::Select)?;
                    let name = match &bound {
                        Expr::Column(c) => c.name.clone(),
                        other => other.to_string(),
                    };
                    items.push((bound, name));
                }
                SelectItem::ExprWithAlias { expr, alias } => {
                    items.push((
                        self.bind(expr, plan.schema(), Clause::Select)?,
                        normalize(alias),
                    ));
                }
                SelectItem::Wildcard(_) => {
                    items.extend(
                        plan.schema()
                            .iter()
                            .map(|f| (Expr::Column(f.clone()), f.name.clone())),
                    );
                }
                SelectItem::QualifiedWildcard(
                    SelectItemQualifiedWildcardKind::ObjectName(name),
                    _,
                ) => {
                    let q = name.to_string().to_lowercase();
                    let fields: Vec<&Field> = plan
                        .schema()
                        .iter()
                        .filter(|f| f.qualifier.as_deref() == Some(q.as_str()))
                        .collect();
                    if fields.is_empty() {
                        return Err(format!("table or alias '{q}' not found in FROM"));
                    }
                    items.extend(
                        fields
                            .into_iter()
                            .map(|f| (Expr::Column(f.clone()), f.name.clone())),
                    );
                }
                other => return Err(format!("not supported in this front end: {other}")),
            }
        }

        // 4. GROUP BY and aggregates. HAVING is bound like the SELECT list.
        let group_exprs = match &select.group_by {
            GroupByExpr::Expressions(exprs, modifiers) if modifiers.is_empty() => exprs
                .iter()
                .map(|e| self.bind(e, plan.schema(), Clause::GroupBy))
                .collect::<Result<Vec<_>>>()?,
            _ => {
                return Err(
                    "not supported in this front end: GROUP BY ALL and grouping sets".into(),
                );
            }
        };
        let having = match &select.having {
            Some(h) => {
                let bound = self.bind(h, plan.schema(), Clause::Select)?;
                expect_boolean(&bound, "HAVING")?;
                Some(bound)
            }
            None => None,
        };
        let is_aggregate = !group_exprs.is_empty()
            || having.is_some()
            || items.iter().any(|(e, _)| e.contains_aggregate());
        if is_aggregate {
            let mut aggregates = Vec::new();
            for e in items.iter().map(|(e, _)| e).chain(having.iter()) {
                collect_aggregates(e, &mut aggregates);
            }
            // Every column in the output must be grouped, or appear only inside an aggregate.
            for e in items.iter().map(|(e, _)| e).chain(having.iter()) {
                check_grouped(e, &group_exprs)?;
            }
            let schema = group_exprs
                .iter()
                .chain(aggregates.iter())
                .map(|e| output_field(e, None))
                .collect();
            plan = Plan::Aggregate {
                input: Box::new(plan),
                group_by: group_exprs,
                aggregates,
                schema,
            };
            if let Some(predicate) = having {
                plan = Plan::Filter {
                    input: Box::new(plan),
                    predicate,
                };
            }
        }

        // 5. Projection: the output schema of the query.
        let schema = items
            .iter()
            .map(|(e, name)| output_field(e, Some(name)))
            .collect();
        plan = Plan::Projection {
            input: Box::new(plan),
            exprs: items,
            schema,
        };

        // 6. ORDER BY refers to output columns, by name or position.
        if let Some(order_by) = &query.order_by {
            let OrderByKind::Expressions(exprs) = &order_by.kind else {
                return Err("not supported in this front end: ORDER BY ALL".into());
            };
            let keys = exprs
                .iter()
                .map(|o| {
                    Ok((
                        self.bind_output(&o.expr, plan.schema())?,
                        o.options.asc.unwrap_or(true),
                    ))
                })
                .collect::<Result<Vec<_>>>()?;
            plan = Plan::Sort {
                input: Box::new(plan),
                keys,
            };
        }

        // 7. LIMIT.
        match &query.limit_clause {
            None => {}
            Some(LimitClause::LimitOffset {
                limit: Some(limit),
                offset: None,
                limit_by,
            }) if limit_by.is_empty() => {
                let fetch = match limit {
                    ast::Expr::Value(v) => match &v.value {
                        Value::Number(n, _) => n.parse::<u64>().ok(),
                        _ => None,
                    },
                    _ => None,
                };
                let fetch = fetch.ok_or_else(|| {
                    format!("LIMIT must be a non-negative integer, found {limit}")
                })?;
                plan = Plan::Limit {
                    input: Box::new(plan),
                    fetch,
                };
            }
            Some(_) => return Err("not supported in this front end: OFFSET".into()),
        }
        Ok(plan)
    }

    fn plan_from(&self, from: &[ast::TableWithJoins]) -> Result<Plan> {
        let [first] = from else {
            return Err("expected one table, joined with JOIN ... ON".into());
        };
        let mut plan = self.plan_table(&first.relation)?;
        for join in &first.joins {
            let right = self.plan_table(&join.relation)?;
            // Two relations may not share a name: `o.id` must mean one thing.
            for f in right.schema() {
                if plan.schema().iter().any(|g| g.qualifier == f.qualifier) {
                    let q = f.qualifier.clone().unwrap_or_default();
                    return Err(format!("table name or alias '{q}' is used twice in FROM"));
                }
            }
            let (kind, constraint) = match &join.join_operator {
                JoinOperator::Join(c) | JoinOperator::Inner(c) => (JoinKind::Inner, c),
                JoinOperator::Left(c) | JoinOperator::LeftOuter(c) => (JoinKind::Left, c),
                _ => {
                    return Err(
                        "not supported in this front end: joins other than INNER and LEFT".into(),
                    );
                }
            };
            let JoinConstraint::On(on) = constraint else {
                return Err("not supported in this front end: joins without ON".into());
            };
            // A LEFT join makes every column of the right side nullable: unmatched rows get NULLs.
            let right_fields = right.schema().iter().map(|f| Field {
                nullable: f.nullable || kind == JoinKind::Left,
                ..f.clone()
            });
            let schema: Vec<Field> = plan.schema().iter().cloned().chain(right_fields).collect();
            // ON is bound against both sides, before the nullability change matters.
            let scope: Vec<Field> = plan
                .schema()
                .iter()
                .chain(right.schema())
                .cloned()
                .collect();
            let on = self.bind(on, &scope, Clause::JoinOn)?;
            expect_boolean(&on, "JOIN ... ON")?;
            plan = Plan::Join {
                left: Box::new(plan),
                right: Box::new(right),
                kind,
                on,
                schema,
            };
        }
        Ok(plan)
    }

    fn plan_table(&self, factor: &TableFactor) -> Result<Plan> {
        let TableFactor::Table { name, alias, .. } = factor else {
            return Err(
                "not supported in this front end: subqueries and table functions in FROM".into(),
            );
        };
        let table = name.to_string().to_lowercase();
        let Some(columns) = self.catalog.get(table.as_str()) else {
            let names: Vec<&str> = self.catalog.keys().copied().collect();
            return Err(format!(
                "table '{table}' not found{}",
                suggestion(&table, &names)
            ));
        };
        let alias = alias.as_ref().map(|a| normalize(&a.name));
        // With an alias, only the alias can qualify a column; the table name is hidden.
        let qualifier = alias.clone().unwrap_or_else(|| table.clone());
        let schema = columns
            .iter()
            .map(|(n, ty, nullable)| Field {
                qualifier: Some(qualifier.clone()),
                name: n.to_string(),
                ty: *ty,
                nullable: *nullable,
            })
            .collect();
        Ok(Plan::TableScan {
            table,
            alias,
            schema,
        })
    }

    /// Binds one expression: resolve names in `scope`, type every node, insert casts.
    fn bind(&self, e: &ast::Expr, scope: &[Field], clause: Clause) -> Result<Expr> {
        match e {
            ast::Expr::Identifier(id) => resolve(None, &normalize(id), scope),
            ast::Expr::CompoundIdentifier(parts) => match parts.as_slice() {
                [q, c] => resolve(Some(&normalize(q)), &normalize(c), scope),
                _ => Err(format!("unsupported name {e}: use column or table.column")),
            },
            ast::Expr::Value(v) => literal(&v.value),
            ast::Expr::Nested(inner) => self.bind(inner, scope, clause),
            ast::Expr::UnaryOp {
                op: UnaryOperator::Not,
                expr,
            } => {
                let inner = self.bind(expr, scope, clause)?;
                expect_boolean(&inner, "NOT")?;
                Ok(Expr::Not(Box::new(inner)))
            }
            ast::Expr::UnaryOp {
                op: UnaryOperator::Minus,
                expr,
            } => {
                let inner = self.bind(expr, scope, clause)?;
                if !is_numeric(inner.data_type()) {
                    return Err(format!(
                        "cannot negate {inner}: it is {}",
                        inner.data_type()
                    ));
                }
                Ok(Expr::Negative(Box::new(inner)))
            }
            ast::Expr::IsNull(inner) | ast::Expr::IsNotNull(inner) => Ok(Expr::IsNull {
                expr: Box::new(self.bind(inner, scope, clause)?),
                negated: matches!(e, ast::Expr::IsNotNull(_)),
            }),
            ast::Expr::BinaryOp { left, op, right } => {
                let op = binary_op(op)?;
                let l = self.bind(left, scope, clause)?;
                let r = self.bind(right, scope, clause)?;
                type_binary(l, op, r)
            }
            ast::Expr::Function(func) => self.bind_function(func, scope, clause),
            ast::Expr::Subquery(_) | ast::Expr::Exists { .. } | ast::Expr::InSubquery { .. } => {
                Err("not supported in this front end: subqueries".into())
            }
            other => Err(format!("not supported in this front end: {other}")),
        }
    }

    fn bind_function(&self, func: &ast::Function, scope: &[Field], clause: Clause) -> Result<Expr> {
        let name = func.name.to_string().to_lowercase();
        let func_name: &'static str = match name.as_str() {
            "count" => "count",
            "sum" => "sum",
            "avg" => "avg",
            "min" => "min",
            "max" => "max",
            _ => return Err(format!("unknown function '{name}'")),
        };
        if matches!(clause, Clause::Where | Clause::JoinOn | Clause::GroupBy) {
            return Err(format!(
                "aggregate functions are not allowed in {}",
                clause.name()
            ));
        }
        let FunctionArguments::List(list) = &func.args else {
            return Err(format!("{name} needs an argument list"));
        };
        if func.over.is_some() || func.filter.is_some() || list.duplicate_treatment.is_some() {
            return Err(
                "not supported in this front end: OVER, FILTER and DISTINCT in aggregates".into(),
            );
        }
        let arg = match list.args.as_slice() {
            [FunctionArg::Unnamed(FunctionArgExpr::Wildcard)] if func_name == "count" => None,
            [FunctionArg::Unnamed(FunctionArgExpr::Expr(a))] => {
                let bound = self.bind(a, scope, clause)?;
                if bound.contains_aggregate() {
                    return Err(format!("aggregate calls cannot be nested: {name}({bound})"));
                }
                Some(bound)
            }
            _ => return Err(format!("{name} takes exactly one argument")),
        };
        let arg_ty = arg.as_ref().map(|a| a.data_type());
        let ty = match (func_name, arg_ty) {
            ("count", _) => DataType::Int64,
            ("sum", Some(t)) if is_numeric(t) => t,
            ("avg", Some(t)) if is_numeric(t) => DataType::Float64,
            ("min" | "max", Some(t)) => t,
            (_, Some(t)) => return Err(format!("{name} is not defined for {t}")),
            (_, None) => return Err(format!("{name}(*) is only valid for count")),
        };
        Ok(Expr::Aggregate {
            func: func_name,
            arg: arg.map(Box::new),
            ty,
        })
    }

    /// ORDER BY keys: an output column name, `qualifier.name`, or a 1-based position.
    fn bind_output(&self, e: &ast::Expr, output: &[Field]) -> Result<Expr> {
        if let ast::Expr::Value(v) = e
            && let Value::Number(n, _) = &v.value
        {
            let i: usize = n
                .parse()
                .map_err(|_| format!("bad ORDER BY position {n}"))?;
            return output
                .get(i.wrapping_sub(1))
                .map(|f| Expr::Column(f.clone()))
                .ok_or_else(|| format!("ORDER BY position {i} is not in the select list"));
        }
        match e {
            ast::Expr::Identifier(_) | ast::Expr::CompoundIdentifier(_) => {
                self.bind(e, output, Clause::Select)
            }
            _ => Err("this front end can ORDER BY output columns only, by name or position".into()),
        }
    }
}

// ---------------------------------------------------------------- name resolution and typing

fn normalize(id: &ast::Ident) -> String {
    // Unquoted identifiers are case-insensitive; quoted ones keep their case.
    if id.quote_style.is_some() {
        id.value.clone()
    } else {
        id.value.to_lowercase()
    }
}

fn resolve(qualifier: Option<&str>, name: &str, scope: &[Field]) -> Result<Expr> {
    if let Some(q) = qualifier
        && !scope.iter().any(|f| f.qualifier.as_deref() == Some(q))
    {
        let mut quals: Vec<&str> = scope
            .iter()
            .filter_map(|f| f.qualifier.as_deref())
            .collect();
        quals.dedup();
        return Err(format!(
            "table or alias '{q}' not found in FROM{}",
            suggestion(q, &quals)
        ));
    }
    let matches: Vec<&Field> = scope
        .iter()
        .filter(|f| f.name == name && (qualifier.is_none() || f.qualifier.as_deref() == qualifier))
        .collect();
    match matches.as_slice() {
        [one] => Ok(Expr::Column((*one).clone())),
        [] => {
            let candidates: Vec<&str> = scope
                .iter()
                .filter(|f| qualifier.is_none() || f.qualifier.as_deref() == qualifier)
                .map(|f| f.name.as_str())
                .collect();
            let shown = match qualifier {
                Some(q) => format!("{q}.{name}"),
                None => name.to_string(),
            };
            Err(format!(
                "column '{shown}' not found{}",
                suggestion(name, &candidates)
            ))
        }
        many => {
            let options: Vec<String> = many.iter().map(|f| f.qualified_name()).collect();
            Err(format!(
                "column '{name}' is ambiguous: it could be {}",
                options.join(" or ")
            ))
        }
    }
}

/// "Did you mean ...?" for the closest name within two edits.
fn suggestion(wrong: &str, candidates: &[&str]) -> String {
    candidates
        .iter()
        .map(|c| (edit_distance(wrong, c), *c))
        .filter(|(d, _)| *d <= 2)
        .min()
        .map(|(_, c)| format!(". Did you mean '{c}'?"))
        .unwrap_or_default()
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            cur.push(
                (prev[j] + usize::from(ca != *cb))
                    .min(prev[j + 1] + 1)
                    .min(cur[j] + 1),
            );
        }
        prev = cur;
    }
    prev[b.len()]
}

fn literal(v: &Value) -> Result<Expr> {
    let (text, ty) = match v {
        Value::Number(n, _) if n.contains(['.', 'e', 'E']) => (n.clone(), DataType::Float64),
        Value::Number(n, _) => {
            n.parse::<i64>()
                .map_err(|_| format!("integer literal {n} does not fit in Int64"))?;
            (n.clone(), DataType::Int64)
        }
        Value::SingleQuotedString(s) => (format!("'{s}'"), DataType::Utf8),
        Value::Boolean(b) => (b.to_string(), DataType::Boolean),
        Value::Null => ("NULL".to_string(), DataType::Null),
        other => return Err(format!("not supported in this front end: literal {other}")),
    };
    Ok(Expr::Literal { text, ty })
}

fn binary_op(op: &BinaryOperator) -> Result<Op> {
    Ok(match op {
        BinaryOperator::Plus => Op::Plus,
        BinaryOperator::Minus => Op::Minus,
        BinaryOperator::Multiply => Op::Multiply,
        BinaryOperator::Divide => Op::Divide,
        BinaryOperator::Eq => Op::Eq,
        BinaryOperator::NotEq => Op::NotEq,
        BinaryOperator::Lt => Op::Lt,
        BinaryOperator::LtEq => Op::LtEq,
        BinaryOperator::Gt => Op::Gt,
        BinaryOperator::GtEq => Op::GtEq,
        BinaryOperator::And => Op::And,
        BinaryOperator::Or => Op::Or,
        other => return Err(format!("not supported in this front end: operator {other}")),
    })
}

fn is_numeric(t: DataType) -> bool {
    matches!(t, DataType::Int64 | DataType::Float64 | DataType::Null)
}

fn expect_boolean(e: &Expr, place: &str) -> Result<()> {
    match e.data_type() {
        DataType::Boolean | DataType::Null => Ok(()),
        t => Err(format!("{place} needs a Boolean, but {e} is {t}")),
    }
}

/// Types a binary expression. The one implicit conversion: Int64 widens to Float64.
fn type_binary(l: Expr, op: Op, r: Expr) -> Result<Expr> {
    use DataType::*;
    let (lt, rt) = (l.data_type(), r.data_type());
    if matches!(op, Op::And | Op::Or) {
        for side in [&l, &r] {
            expect_boolean(side, op.symbol())?;
        }
        return Ok(Expr::Binary {
            left: Box::new(l),
            op,
            right: Box::new(r),
            ty: Boolean,
        });
    }
    let widen = |e: Expr, other: DataType| match (e.data_type(), other) {
        (Int64, Float64) => Expr::Cast {
            expr: Box::new(e),
            ty: Float64,
        },
        _ => e,
    };
    // The common type both sides are converted to; NULL takes the type of the other side.
    let common = match (lt, rt) {
        (Null, t) | (t, Null) => t,
        (a, b) if a == b => a,
        (Int64, Float64) | (Float64, Int64) => Float64,
        _ => {
            return Err(format!(
                "cannot apply {} to {lt} and {rt}: {l} {} {r}",
                op.symbol(),
                op.symbol()
            ));
        }
    };
    if !op.is_comparison() && !is_numeric(common) {
        return Err(format!(
            "arithmetic needs numbers, but {l} {} {r} is {common}",
            op.symbol()
        ));
    }
    let ty = if op.is_comparison() { Boolean } else { common };
    let (l, r) = (widen(l, rt), widen(r, lt));
    Ok(Expr::Binary {
        left: Box::new(l),
        op,
        right: Box::new(r),
        ty,
    })
}

fn collect_aggregates(e: &Expr, out: &mut Vec<Expr>) {
    match e {
        Expr::Aggregate { .. } => {
            if !out.contains(e) {
                out.push(e.clone());
            }
        }
        Expr::Binary { left, right, .. } => {
            collect_aggregates(left, out);
            collect_aggregates(right, out);
        }
        Expr::Not(x)
        | Expr::Negative(x)
        | Expr::Cast { expr: x, .. }
        | Expr::IsNull { expr: x, .. } => collect_aggregates(x, out),
        Expr::Column(_) | Expr::Literal { .. } => {}
    }
}

/// After GROUP BY, an expression may use group keys and aggregates, nothing else.
fn check_grouped(e: &Expr, group_by: &[Expr]) -> Result<()> {
    if group_by.contains(e) {
        return Ok(());
    }
    match e {
        Expr::Aggregate { .. } | Expr::Literal { .. } => Ok(()),
        Expr::Column(c) => Err(format!(
            "{} must appear in GROUP BY or be used inside an aggregate",
            c.qualified_name()
        )),
        Expr::Binary { left, right, .. } => {
            check_grouped(left, group_by)?;
            check_grouped(right, group_by)
        }
        Expr::Not(x)
        | Expr::Negative(x)
        | Expr::Cast { expr: x, .. }
        | Expr::IsNull { expr: x, .. } => check_grouped(x, group_by),
    }
}

/// The schema field an expression produces. Columns keep their qualifier; anything else is
/// named by its alias or by its own text, as DataFusion does.
fn output_field(e: &Expr, alias: Option<&str>) -> Field {
    match (e, alias) {
        (Expr::Column(c), Some(a)) if c.name == a => c.clone(),
        (Expr::Column(c), None) => c.clone(),
        _ => Field {
            qualifier: None,
            name: alias.map(str::to_string).unwrap_or_else(|| e.to_string()),
            ty: e.data_type(),
            nullable: e.nullable(),
        },
    }
}

// ---------------------------------------------------------------- the demo

const CASES: &[(&str, &str)] = &[
    (
        "Join, filter, group, sort, limit",
        "SELECT c.region, count(*) AS n, sum(o.amount) AS total FROM orders o JOIN customers c ON o.customer_id = c.id WHERE o.amount > 50 GROUP BY c.region ORDER BY total DESC LIMIT 3",
    ),
    (
        "SELECT * expands during binding",
        "SELECT * FROM customers WHERE region = 'east'",
    ),
    (
        "Int64 meets Float64: a cast is inserted",
        "SELECT id, amount * 1.5 AS with_fee FROM orders WHERE amount > 10.5",
    ),
    (
        "LEFT JOIN makes the right side nullable",
        "SELECT c.name, o.amount FROM customers c LEFT JOIN orders o ON o.customer_id = c.id",
    ),
    (
        "HAVING filters groups",
        "SELECT customer_id, avg(amount) AS mean FROM orders GROUP BY customer_id HAVING count(*) > 1 ORDER BY 2 DESC",
    ),
    ("Typo in a column name", "SELECT amout FROM orders"),
    ("Typo in a table name", "SELECT id FROM ordrs"),
    (
        "Ambiguous column",
        "SELECT id FROM orders o JOIN customers c ON o.customer_id = c.id",
    ),
    (
        "A table name hidden by its alias",
        "SELECT orders.amount FROM orders o",
    ),
    (
        "Comparing text with a number",
        "SELECT name FROM customers WHERE region > 5",
    ),
    (
        "WHERE that is not a predicate",
        "SELECT id FROM orders WHERE amount",
    ),
    (
        "Aggregate in WHERE",
        "SELECT customer_id FROM orders WHERE sum(amount) > 100 GROUP BY customer_id",
    ),
    (
        "Column not in GROUP BY",
        "SELECT c.name, count(*) FROM customers c GROUP BY c.region",
    ),
    ("sum of text", "SELECT sum(name) FROM customers"),
    (
        "Outside this front end: a subquery",
        "SELECT id FROM customers WHERE id IN (SELECT customer_id FROM orders)",
    ),
];

async fn datafusion_plan(ctx: &datafusion::prelude::SessionContext, sql: &str) -> String {
    // The analyzed plan: after DataFusion's own binding and type coercion, before optimization.
    let explain = match ctx.sql(&format!("EXPLAIN VERBOSE {sql}")).await {
        Ok(df) => df,
        Err(e) => {
            return format!(
                "ERROR: {}",
                e.strip_backtrace().lines().next().unwrap_or("")
            );
        }
    };
    let batches = match explain.collect().await {
        Ok(b) => b,
        Err(e) => {
            return format!(
                "ERROR: {}",
                e.strip_backtrace().lines().next().unwrap_or("")
            );
        }
    };
    use datafusion::arrow::array::{Array, AsArray};
    // EXPLAIN VERBOSE prints "SAME TEXT AS ABOVE" when a step changed nothing, so keep the last
    // real text seen.
    let mut last = String::new();
    for batch in &batches {
        let types = batch.column(0).as_string::<i32>();
        let plans = batch.column(1).as_string::<i32>();
        for i in 0..types.len() {
            if plans.value(i) != "SAME TEXT AS ABOVE" {
                last = plans.value(i).to_string();
            }
            if types.value(i) == "analyzed_logical_plan" {
                return last;
            }
        }
    }
    "ERROR: no analyzed plan in EXPLAIN VERBOSE".into()
}

#[tokio::main]
async fn main() -> datafusion::error::Result<()> {
    use datafusion::arrow::datatypes::{DataType as ArrowType, Field as ArrowField, Schema};
    use datafusion::datasource::MemTable;
    use std::sync::Arc;

    let catalog = demo_catalog();
    // The same catalog, registered in DataFusion as empty tables.
    let ctx = datafusion::prelude::SessionContext::new();
    for (table, columns) in &catalog {
        let fields: Vec<ArrowField> = columns
            .iter()
            .map(|(n, ty, nullable)| {
                let t = match ty {
                    DataType::Int64 => ArrowType::Int64,
                    DataType::Float64 => ArrowType::Float64,
                    DataType::Utf8 => ArrowType::Utf8,
                    DataType::Boolean => ArrowType::Boolean,
                    DataType::Null => ArrowType::Null,
                };
                ArrowField::new(*n, t, *nullable)
            })
            .collect();
        let schema = Arc::new(Schema::new(fields));
        ctx.register_table(*table, Arc::new(MemTable::try_new(schema, vec![vec![]])?))?;
    }

    let frontend = Frontend::new(catalog);
    for (title, sql) in CASES {
        println!("=== {title}\n{sql}");
        match frontend.plan_sql(sql) {
            Ok(plan) => print!("-- ours\nschema: {}\n{plan}", schema_string(plan.schema())),
            Err(e) => println!("-- ours\nERROR: {e}"),
        }
        println!("-- datafusion\n{}\n", datafusion_plan(&ctx, sql).await);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(sql: &str) -> Result<String> {
        let p = Frontend::new(demo_catalog()).plan_sql(sql)?;
        Ok(format!("schema: {}\n{p}", schema_string(p.schema())))
    }

    #[test]
    fn plans_the_full_query() {
        let expected = "\
schema: region Utf8 NOT NULL, n Int64 NOT NULL, total Int64
Limit: 3
  Sort: total DESC NULLS FIRST
    Projection: c.region, count(*) AS n, sum(o.amount) AS total
      Aggregate: groupBy=[c.region], aggr=[count(*), sum(o.amount)]
        Filter: o.amount > 50
          Inner Join: o.customer_id = c.id
            TableScan: orders AS o
            TableScan: customers AS c
";
        assert_eq!(plan(CASES[0].1).unwrap(), expected);
    }

    #[test]
    fn star_expands_to_every_column() {
        let p = plan("SELECT * FROM customers").unwrap();
        assert!(
            p.contains("Projection: customers.id, customers.name, customers.region"),
            "{p}"
        );
    }

    #[test]
    fn integer_widens_to_float() {
        let p = plan("SELECT amount * 1.5 AS f FROM orders").unwrap();
        assert!(
            p.contains("CAST(orders.amount AS Float64) * 1.5 AS f"),
            "{p}"
        );
        assert!(p.starts_with("schema: f Float64 NOT NULL"), "{p}");
    }

    #[test]
    fn left_join_makes_right_side_nullable() {
        let p = plan(
            "SELECT c.name, o.amount FROM customers c LEFT JOIN orders o ON o.customer_id = c.id",
        )
        .unwrap();
        assert!(
            p.starts_with("schema: name Utf8 NOT NULL, amount Int64\n"),
            "{p}"
        );
    }

    #[test]
    fn suggests_close_names() {
        assert_eq!(
            plan("SELECT amout FROM orders").unwrap_err(),
            "column 'amout' not found. Did you mean 'amount'?"
        );
        assert_eq!(
            plan("SELECT id FROM ordrs").unwrap_err(),
            "table 'ordrs' not found. Did you mean 'orders'?"
        );
    }

    #[test]
    fn rejects_ambiguous_and_hidden_names() {
        let e =
            plan("SELECT id FROM orders o JOIN customers c ON o.customer_id = c.id").unwrap_err();
        assert_eq!(e, "column 'id' is ambiguous: it could be o.id or c.id");
        let e = plan("SELECT orders.amount FROM orders o").unwrap_err();
        assert!(e.starts_with("table or alias 'orders' not found"), "{e}");
    }

    #[test]
    fn checks_types() {
        assert!(
            plan("SELECT name FROM customers WHERE region > 5")
                .unwrap_err()
                .starts_with("cannot apply >")
        );
        assert_eq!(
            plan("SELECT id FROM orders WHERE amount").unwrap_err(),
            "WHERE needs a Boolean, but orders.amount is Int64"
        );
        assert_eq!(
            plan("SELECT sum(name) FROM customers").unwrap_err(),
            "sum is not defined for Utf8"
        );
    }

    #[test]
    fn enforces_aggregate_rules() {
        assert_eq!(
            plan("SELECT customer_id FROM orders WHERE sum(amount) > 1 GROUP BY customer_id")
                .unwrap_err(),
            "aggregate functions are not allowed in WHERE"
        );
        assert_eq!(
            plan("SELECT c.name, count(*) FROM customers c GROUP BY c.region").unwrap_err(),
            "c.name must appear in GROUP BY or be used inside an aggregate"
        );
        let p = plan(CASES[4].1).unwrap();
        assert!(p.contains("Filter: count(*) > 1\n"), "{p}");
        assert!(p.contains("aggr=[avg(orders.amount), count(*)]"), "{p}");
    }
}
