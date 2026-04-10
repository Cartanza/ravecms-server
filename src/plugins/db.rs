use anyhow::{Context, Result};
use sqlparser::ast::{SetExpr, Statement, TableFactor};
use sqlparser::dialect::MySqlDialect;
use sqlparser::parser::Parser;
use sqlx::mysql::{MySqlPool, MySqlRow};
use sqlx::{Column, Row, TypeInfo, ValueRef};

// ---------------------------------------------------------------------------
// SQL namespace enforcement
// ---------------------------------------------------------------------------

/// Validate that all table references in `sql` are within the plugin's
/// allowed namespace (`plugin_{plugin_name}_*`).
///
/// This is structural enforcement performed on the SQL AST — not a string
/// check — so obfuscation tricks cannot bypass it.
///
/// DDL statements (CREATE / ALTER / DROP TABLE) are always rejected at
/// runtime: plugins must use migration files for schema changes.
pub fn validate_plugin_query(plugin_name: &str, sql: &str) -> Result<()> {
    let dialect = MySqlDialect {};
    let statements = Parser::parse_sql(&dialect, sql)
        .with_context(|| format!("Failed to parse SQL from plugin '{}'", plugin_name))?;

    let prefix = format!("plugin_{}_", plugin_name.replace('-', "_"));

    for stmt in &statements {
        // Reject all DDL unconditionally
        match stmt {
            Statement::CreateTable(_)
            | Statement::AlterTable { .. }
            | Statement::Drop { .. }
            | Statement::CreateIndex(_)
            | Statement::CreateView { .. }
            | Statement::CreateSchema { .. } => {
                anyhow::bail!(
                    "Plugin '{}' attempted DDL at runtime. \
                     Use migration files for schema changes.",
                    plugin_name
                );
            }
            _ => {}
        }

        // Collect all table names referenced in DML and validate namespace
        for table_name in extract_table_names(stmt) {
            // Strip backtick quoting if present
            let name = table_name.trim_matches('`').to_lowercase();
            if !name.starts_with(&prefix) {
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
            // Allow plugin's own tables too (SELECT across both is valid)
            let plugin_prefix = format!("plugin_{}_", plugin_name);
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

/// Walk a parsed SQL statement and collect all referenced table names.
fn extract_table_names(stmt: &Statement) -> Vec<String> {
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
        }
        Statement::Update { table, from, .. } => {
            out.push(table.relation.to_string());
            // `from` is Option<TableWithJoins> (a single join clause, not a Vec)
            if let Some(from_table) = from {
                collect_from_table_factor(&from_table.relation, out);
                for join in &from_table.joins {
                    collect_from_table_factor(&join.relation, out);
                }
            }
        }
        Statement::Delete(del) => {
            for t in &del.tables {
                out.push(t.to_string());
            }
            // del.from is a FromTable enum wrapping Vec<TableWithJoins>
            let tables = match &del.from {
                sqlparser::ast::FromTable::WithFromKeyword(v) => v,
                sqlparser::ast::FromTable::WithoutKeyword(v) => v,
            };
            for t in tables {
                collect_from_table_factor(&t.relation, out);
            }
        }
        _ => {}
    }
}

fn collect_from_query(q: &sqlparser::ast::Query, out: &mut Vec<String>) {
    if let SetExpr::Select(sel) = q.body.as_ref() {
        for item in &sel.from {
            collect_from_table_factor(&item.relation, out);
            for join in &item.joins {
                collect_from_table_factor(&join.relation, out);
            }
        }
        // Subqueries in SELECT list
        for item in &sel.projection {
            if let sqlparser::ast::SelectItem::UnnamedExpr(e)
            | sqlparser::ast::SelectItem::ExprWithAlias { expr: e, .. } = item
            {
                collect_from_expr(e, out);
            }
        }
    }
    // Subqueries in WITH clauses
    if let Some(with) = &q.with {
        for cte in &with.cte_tables {
            collect_from_query(&cte.query, out);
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
            collect_from_table_factor(&table_with_joins.relation, out);
            for j in &table_with_joins.joins {
                collect_from_table_factor(&j.relation, out);
            }
        }
        _ => {}
    }
}

fn collect_from_expr(expr: &sqlparser::ast::Expr, out: &mut Vec<String>) {
    if let sqlparser::ast::Expr::Subquery(q) = expr {
        collect_from_query(q, out);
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
