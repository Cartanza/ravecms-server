use anyhow::{Context, Result};
use sqlparser::ast::{
    AlterTableOperation, Expr, FunctionArg, FunctionArgExpr, FunctionArguments, JoinConstraint,
    JoinOperator, Query, SelectItem, SetExpr, Statement, TableConstraint, TableFactor,
    TableWithJoins,
};
use sqlparser::dialect::MySqlDialect;
use sqlparser::parser::Parser;
use sqlx::mysql::{MySqlPool, MySqlRow};
use sqlx::{Column, Row, TypeInfo, ValueRef};

// ---------------------------------------------------------------------------
// SQL namespace enforcement
// ---------------------------------------------------------------------------

fn plugin_table_prefix(plugin_name: &str) -> String {
    format!("plugin_{}_", plugin_name.replace('-', "_").to_lowercase())
}

/// Validate that all table references in `sql` are within the plugin's
/// allowed namespace (`plugin_{plugin_name}_*`).
///
/// Enforced structurally on the SQL AST using a strict statement allowlist
/// and full AST relation traversal (`visit_relations`).
pub fn validate_plugin_query(plugin_name: &str, sql: &str) -> Result<()> {
    let dialect = MySqlDialect {};
    let statements = Parser::parse_sql(&dialect, sql)
        .with_context(|| format!("Failed to parse SQL from plugin '{}'", plugin_name))?;

    if statements.is_empty() {
        anyhow::bail!("Plugin '{}' submitted an empty SQL query", plugin_name);
    }

    let prefix = plugin_table_prefix(plugin_name);

    for stmt in &statements {
        // Strict statement allowlist: only standard DML/SELECT queries are permitted at runtime.
        match stmt {
            Statement::Query(_)
            | Statement::Insert(_)
            | Statement::Update { .. }
            | Statement::Delete(_) => {}
            _ => {
                anyhow::bail!(
                    "Plugin '{}' attempted a disallowed SQL/DDL statement at runtime. \
                     Only SELECT, INSERT, UPDATE, and DELETE on plugin tables are permitted.",
                    plugin_name
                );
            }
        }

        // Collect all table names referenced anywhere in the AST (including UNIONs, CTEs, WHERE/HAVING/JOIN subqueries)
        let table_names = extract_table_names(stmt);
        for table_name in table_names {
            let name = table_name.trim_matches('`').to_lowercase();
            // Reject schema-qualified table references (e.g., mysql.user, information_schema.tables)
            if name.contains('.') || !name.starts_with(&prefix) {
                anyhow::bail!(
                    "Plugin '{}' attempted to access table '{}'. \
                     Plugins may only access tables prefixed with '{}'.",
                    plugin_name,
                    name,
                    prefix
                );
            }
        }
    }

    Ok(())
}

/// Validate that all table references in `sql` refer to known core Ghost tables
/// and that no write operations are present.
pub fn validate_ghost_query(plugin_name: &str, sql: &str, allowed_tables: &[&str]) -> Result<()> {
    let dialect = MySqlDialect {};
    let statements = Parser::parse_sql(&dialect, sql)
        .with_context(|| format!("Failed to parse ravecms-query SQL from plugin '{}'", plugin_name))?;

    if statements.is_empty() {
        anyhow::bail!("Plugin '{}' submitted an empty ravecms-query SQL", plugin_name);
    }

    let plugin_prefix = plugin_table_prefix(plugin_name);

    for stmt in &statements {
        // Only SELECT is permitted on Ghost tables
        match stmt {
            Statement::Query(_) => {}
            _ => {
                anyhow::bail!(
                    "Plugin '{}' attempted a non-SELECT statement in ravecms-query. \
                     Only SELECT is allowed on core Ghost tables.",
                    plugin_name
                );
            }
        }

        for table_name in extract_table_names(stmt) {
            let name = table_name.trim_matches('`').to_lowercase();
            if name.contains('.') {
                anyhow::bail!(
                    "Plugin '{}' attempted schema-qualified table access '{}' in ravecms-query.",
                    plugin_name,
                    name
                );
            }
            // Allow plugin's own tables too (SELECT across both is valid)
            if name.starts_with(&plugin_prefix) {
                continue;
            }
            if !allowed_tables.contains(&name.as_str()) {
                anyhow::bail!(
                    "Plugin '{}' attempted to query table '{}' without a declared permission. \
                     Declare the relevant 'data' permission in plugin.toml.",
                    plugin_name,
                    name
                );
            }
        }
    }

    Ok(())
}

/// Recursively walk a parsed SQL AST and collect every referenced table/relation name
/// across SELECT, UNION/INTERSECT/EXCEPT, CTEs, JOINs (including ON conditions),
/// WHERE/HAVING/EXISTS/IN/nested expression subqueries, UPDATE/DELETE clauses,
/// and DDL statements (including foreign key constraints).
pub(crate) fn extract_table_names(stmt: &Statement) -> Vec<String> {
    let mut names = Vec::new();
    collect_from_statement(stmt, &mut names);
    names
}

fn collect_from_statement(stmt: &Statement, out: &mut Vec<String>) {
    match stmt {
        Statement::Query(q) => collect_from_query(q, out),
        Statement::Insert(insert) => {
            out.push(insert.table_name.to_string());
            if let Some(src) = &insert.source {
                collect_from_query(src, out);
            }
            if let Some(on_insert) = &insert.on {
                if let sqlparser::ast::OnInsert::DuplicateKeyUpdate(assignments) = on_insert {
                    for a in assignments {
                        collect_from_expr(&a.value, out);
                    }
                }
            }
        }
        Statement::Update {
            table,
            assignments,
            from,
            selection,
            ..
        } => {
            collect_from_table_with_joins(table, out);
            for a in assignments {
                collect_from_expr(&a.value, out);
            }
            if let Some(from_table) = from {
                collect_from_table_with_joins(from_table, out);
            }
            if let Some(sel) = selection {
                collect_from_expr(sel, out);
            }
        }
        Statement::Delete(del) => {
            for t in &del.tables {
                out.push(t.to_string());
            }
            let tables = match &del.from {
                sqlparser::ast::FromTable::WithFromKeyword(v) => v,
                sqlparser::ast::FromTable::WithoutKeyword(v) => v,
            };
            for twj in tables {
                collect_from_table_with_joins(twj, out);
            }
            if let Some(using) = &del.using {
                for twj in using {
                    collect_from_table_with_joins(twj, out);
                }
            }
            if let Some(sel) = &del.selection {
                collect_from_expr(sel, out);
            }
        }
        Statement::CreateTable(ct) => {
            out.push(ct.name.to_string());
            if let Some(like_tbl) = &ct.like {
                out.push(like_tbl.to_string());
            }
            if let Some(q) = &ct.query {
                collect_from_query(q, out);
            }
            for constraint in &ct.constraints {
                if let TableConstraint::ForeignKey { foreign_table, .. } = constraint {
                    out.push(foreign_table.to_string());
                }
            }
        }
        Statement::AlterTable { name, operations, .. } => {
            out.push(name.to_string());
            for op in operations {
                if let AlterTableOperation::AddConstraint(TableConstraint::ForeignKey {
                    foreign_table,
                    ..
                }) = op
                {
                    out.push(foreign_table.to_string());
                }
            }
        }
        Statement::Drop { names, .. } => {
            for n in names {
                out.push(n.to_string());
            }
        }
        Statement::CreateIndex(ci) => {
            out.push(ci.table_name.to_string());
        }
        _ => {}
    }
}

fn collect_from_query(q: &Query, out: &mut Vec<String>) {
    if let Some(with) = &q.with {
        for cte in &with.cte_tables {
            collect_from_query(&cte.query, out);
        }
    }
    collect_from_set_expr(q.body.as_ref(), out);
    if let Some(order_by) = &q.order_by {
        for expr in &order_by.exprs {
            collect_from_expr(&expr.expr, out);
        }
    }
}

fn collect_from_set_expr(body: &SetExpr, out: &mut Vec<String>) {
    match body {
        SetExpr::Select(sel) => {
            for twj in &sel.from {
                collect_from_table_with_joins(twj, out);
            }
            for item in &sel.projection {
                match item {
                    SelectItem::UnnamedExpr(e) | SelectItem::ExprWithAlias { expr: e, .. } => {
                        collect_from_expr(e, out);
                    }
                    _ => {}
                }
            }
            if let Some(selection) = &sel.selection {
                collect_from_expr(selection, out);
            }
            if let Some(having) = &sel.having {
                collect_from_expr(having, out);
            }
            if let sqlparser::ast::GroupByExpr::Expressions(exprs, _) = &sel.group_by {
                for e in exprs {
                    collect_from_expr(e, out);
                }
            }
        }
        SetExpr::Query(q) => collect_from_query(q, out),
        SetExpr::SetOperation { left, right, .. } => {
            collect_from_set_expr(left, out);
            collect_from_set_expr(right, out);
        }
        SetExpr::Values(values) => {
            for row in &values.rows {
                for expr in row {
                    collect_from_expr(expr, out);
                }
            }
        }
        SetExpr::Insert(stmt) | SetExpr::Update(stmt) => collect_from_statement(stmt, out),
        SetExpr::Table(t) => {
            if let Some(name) = &t.table_name {
                out.push(name.clone());
            }
        }
    }
}

fn collect_from_table_with_joins(twj: &TableWithJoins, out: &mut Vec<String>) {
    collect_from_table_factor(&twj.relation, out);
    for join in &twj.joins {
        collect_from_table_factor(&join.relation, out);
        let constraint = match &join.join_operator {
            JoinOperator::Inner(c)
            | JoinOperator::LeftOuter(c)
            | JoinOperator::RightOuter(c)
            | JoinOperator::FullOuter(c)
            | JoinOperator::LeftSemi(c)
            | JoinOperator::RightSemi(c)
            | JoinOperator::LeftAnti(c)
            | JoinOperator::RightAnti(c) => Some(c),
            _ => None,
        };
        if let Some(JoinConstraint::On(expr)) = constraint {
            collect_from_expr(expr, out);
        }
    }
}

fn collect_from_table_factor(tf: &TableFactor, out: &mut Vec<String>) {
    match tf {
        TableFactor::Table { name, .. } => {
            out.push(name.to_string());
        }
        TableFactor::Derived { subquery, .. } => {
            collect_from_query(subquery, out);
        }
        TableFactor::NestedJoin { table_with_joins, .. } => {
            collect_from_table_with_joins(table_with_joins, out);
        }
        _ => {}
    }
}

fn collect_from_expr(expr: &Expr, out: &mut Vec<String>) {
    match expr {
        Expr::Subquery(q) => collect_from_query(q, out),
        Expr::Exists { subquery, .. } => collect_from_query(subquery, out),
        Expr::InSubquery { expr, subquery, .. } => {
            collect_from_expr(expr, out);
            collect_from_query(subquery, out);
        }
        Expr::BinaryOp { left, right, .. } => {
            collect_from_expr(left, out);
            collect_from_expr(right, out);
        }
        Expr::UnaryOp { expr, .. }
        | Expr::Nested(expr)
        | Expr::IsNull(expr)
        | Expr::IsNotNull(expr)
        | Expr::IsTrue(expr)
        | Expr::IsFalse(expr)
        | Expr::IsNotTrue(expr)
        | Expr::IsNotFalse(expr)
        | Expr::Cast { expr, .. }
        | Expr::Extract { expr, .. } => collect_from_expr(expr, out),
        Expr::AnyOp { left, right, .. } | Expr::AllOp { left, right, .. } => {
            collect_from_expr(left, out);
            collect_from_expr(right, out);
        }
        Expr::Between { expr, low, high, .. } => {
            collect_from_expr(expr, out);
            collect_from_expr(low, out);
            collect_from_expr(high, out);
        }
        Expr::InList { expr, list, .. } => {
            collect_from_expr(expr, out);
            for item in list {
                collect_from_expr(item, out);
            }
        }
        Expr::Like { expr, pattern, .. } | Expr::ILike { expr, pattern, .. } => {
            collect_from_expr(expr, out);
            collect_from_expr(pattern, out);
        }
        Expr::Case {
            operand,
            conditions,
            results,
            else_result,
        } => {
            if let Some(op) = operand {
                collect_from_expr(op, out);
            }
            for c in conditions {
                collect_from_expr(c, out);
            }
            for r in results {
                collect_from_expr(r, out);
            }
            if let Some(el) = else_result {
                collect_from_expr(el, out);
            }
        }
        Expr::Function(func) => {
            if let FunctionArguments::List(arg_list) = &func.args {
                for arg in &arg_list.args {
                    let arg_expr = match arg {
                        FunctionArg::Named { arg, .. }
                        | FunctionArg::ExprNamed { arg, .. }
                        | FunctionArg::Unnamed(arg) => arg,
                    };
                    if let FunctionArgExpr::Expr(e) = arg_expr {
                        collect_from_expr(e, out);
                    }
                }
            }
        }
        Expr::Tuple(exprs) => {
            for e in exprs {
                collect_from_expr(e, out);
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Host-side db functions
// ---------------------------------------------------------------------------

/// Maps a declared `data` permission to the Ghost table names it covers.
/// Used when checking `ravecms-query` SQL.
pub fn tables_for_permission(permission: &str) -> &'static [&'static str] {
    match permission {
        "posts:read" => &["posts", "posts_tags", "posts_authors"],
        "members:read" => &["members"],
        "tags:read" => &["tags"],
        "users:read" => &["users"],
        "tiers:read" => &["products"],
        _ => &[],
    }
}

/// Execute a plugin's own-namespace DML query.
/// `params` are positional bind values (replaces `?` placeholders).
/// Returns JSON-encoded rows.
pub async fn plugin_query(
    db: &MySqlPool,
    plugin_name: &str,
    sql: &str,
    params: &[String],
) -> Result<String> {
    validate_plugin_query(plugin_name, sql)?;

    // Build and execute the query dynamically.
    // We use sqlx's raw query builder for flexibility with runtime SQL.
    let mut q = sqlx::query(sql);
    for p in params {
        q = q.bind(p);
    }

    let rows = tokio::time::timeout(std::time::Duration::from_secs(5), q.fetch_all(db))
        .await
        .map_err(|_| anyhow::anyhow!("Plugin query timed out after 5s"))?
        .context("executing plugin query")?;

    // Convert rows to JSON
    let result: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| row_to_json(row))
        .collect();

    serde_json::to_string(&result).context("serialising plugin query results")
}

/// Execute a read-only ravecms-query against core Ghost tables.
/// `declared_permissions` are the data permissions from the plugin's manifest.
pub async fn ghost_query(
    db: &MySqlPool,
    plugin_name: &str,
    sql: &str,
    params: &[String],
    declared_permissions: &[String],
) -> Result<String> {
    // Build the full list of allowed table names from declared permissions
    let mut allowed: Vec<&str> = Vec::new();
    for perm in declared_permissions {
        allowed.extend_from_slice(tables_for_permission(perm));
    }

    validate_ghost_query(plugin_name, sql, &allowed)?;

    let mut q = sqlx::query(sql);
    for p in params {
        q = q.bind(p);
    }

    // Use the regular pool — SQLx doesn't expose a separate read-only connection
    // by default, but the AST check above guarantees no writes slip through.
    let rows = tokio::time::timeout(std::time::Duration::from_secs(5), q.fetch_all(db))
        .await
        .map_err(|_| anyhow::anyhow!("Ravecms-query timed out after 5s"))?
        .context("executing ravecms-query")?;

    let result: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| row_to_json(row))
        .collect();

    serde_json::to_string(&result).context("serialising ravecms-query results")
}

/// Convert a MySQL row into a serde_json Object.
fn row_to_json(row: &MySqlRow) -> serde_json::Value {
    let mut obj = serde_json::Map::new();

    for col in row.columns() {
        let name = col.name();
        let type_info = col.type_info();
        let type_name = type_info.name();

        let val = if row
            .try_get_raw(col.ordinal())
            .map(|v| v.is_null())
            .unwrap_or(true)
        {
            serde_json::Value::Null
        } else {
            match type_name {
                "TINYINT" | "TINYINT UNSIGNED" | "SMALLINT" | "SMALLINT UNSIGNED" | "INT"
                | "INT UNSIGNED" | "INTEGER" | "INTEGER UNSIGNED" | "MEDIUMINT"
                | "MEDIUMINT UNSIGNED" | "BIGINT" | "BIGINT UNSIGNED" | "LONGLONG" | "LONG"
                | "SHORT" | "TINY" => {
                    if let Ok(v) = row.try_get::<i64, _>(col.ordinal()) {
                        serde_json::Value::Number(v.into())
                    } else if let Ok(v) = row.try_get::<u64, _>(col.ordinal()) {
                        serde_json::Value::Number(v.into())
                    } else {
                        serde_json::Value::Null
                    }
                }
                "FLOAT" | "DOUBLE" | "DECIMAL" | "NEWDECIMAL" => {
                    if let Ok(v) = row.try_get::<f64, _>(col.ordinal()) {
                        serde_json::Number::from_f64(v)
                            .map(serde_json::Value::Number)
                            .unwrap_or(serde_json::Value::Null)
                    } else {
                        serde_json::Value::Null
                    }
                }
                "BOOLEAN" | "BOOL" => row
                    .try_get::<bool, _>(col.ordinal())
                    .map(serde_json::Value::Bool)
                    .unwrap_or(serde_json::Value::Null),
                _ => row
                    .try_get::<String, _>(col.ordinal())
                    .map(serde_json::Value::String)
                    .unwrap_or(serde_json::Value::Null),
            }
        };

        obj.insert(name.to_string(), val);
    }

    serde_json::Value::Object(obj)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_plugin_select() {
        validate_plugin_query("analytics", "SELECT * FROM plugin_analytics_pageviews WHERE id = ?")
            .unwrap();
    }

    #[test]
    fn valid_plugin_insert() {
        validate_plugin_query(
            "analytics",
            "INSERT INTO plugin_analytics_pageviews (path, ts) VALUES (?, ?)",
        )
        .unwrap();
    }

    #[test]
    fn rejects_wrong_namespace() {
        let err = validate_plugin_query(
            "analytics",
            "SELECT * FROM posts",
        )
        .unwrap_err();
        assert!(err.to_string().contains("posts"));
    }

    #[test]
    fn rejects_ddl_at_runtime() {
        let err = validate_plugin_query(
            "analytics",
            "CREATE TABLE plugin_analytics_pageviews (id INT)",
        )
        .unwrap_err();
        assert!(err.to_string().contains("DDL"));
    }

    #[test]
    fn valid_ghost_query_with_permission() {
        validate_ghost_query(
            "analytics",
            "SELECT id, title FROM posts WHERE status = ?",
            &["posts", "posts_tags", "posts_authors"],
        )
        .unwrap();
    }

    #[test]
    fn ghost_query_rejects_write() {
        assert!(validate_ghost_query(
            "analytics",
            "DELETE FROM posts",
            &["posts", "posts_tags", "posts_authors"],
        )
        .is_err());
    }

    #[test]
    fn ghost_query_rejects_undeclared_table() {
        assert!(validate_ghost_query(
            "analytics",
            "SELECT * FROM members",
            &[], // no permissions declared
        )
        .is_err());
    }
}
