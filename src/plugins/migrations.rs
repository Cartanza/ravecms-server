use anyhow::{Context, Result};
use sqlx::mysql::MySqlPool;
use std::path::Path;

/// Name of the host-managed migration tracking table.
const MIGRATIONS_TABLE: &str = "plugin_migrations";

/// Ensure the `plugin_migrations` tracking table exists.
/// Called once at startup before any plugin migrations are applied.
pub async fn ensure_migrations_table(db: &MySqlPool) -> Result<()> {
    sqlx::query(&format!(
        r#"
        CREATE TABLE IF NOT EXISTS `{MIGRATIONS_TABLE}` (
            id          INT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
            plugin_name VARCHAR(128) NOT NULL,
            filename    VARCHAR(255) NOT NULL,
            applied_at  DATETIME     NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE KEY uq_plugin_migration (plugin_name, filename)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
        "#
    ))
    .execute(db)
    .await
    .context("creating plugin_migrations table")?;

    Ok(())
}

/// Run all pending migration files for a plugin.
///
/// Migration files live at `{plugin_dir}/migrations/NNNN_*.sql` and are
/// executed in lexicographic (filename) order. Each file is tracked in
/// `plugin_migrations` so it only runs once.
///
/// The host validates that all table names in the migration SQL belong to the
/// plugin's namespace (`plugin_{name}_*`) before execution.
pub async fn run_migrations(db: &MySqlPool, plugin_name: &str, plugin_dir: &Path) -> Result<()> {
    let migrations_dir = plugin_dir.join("migrations");
    if !migrations_dir.exists() {
        tracing::warn!("Plugin '{}' has no migrations directory at {:?}", plugin_name, migrations_dir);
        return Ok(()); // Plugin has no migrations — that's fine.
    }

    tracing::info!("Checking migrations for plugin '{}' in {:?}", plugin_name, migrations_dir);

    // Collect migration files sorted lexicographically
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&migrations_dir)
        .with_context(|| format!("reading migrations dir for plugin '{}'", plugin_name))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map_or(false, |ext| ext == "sql"))
        .collect();
    files.sort();

    // Fetch already-applied filenames
    let applied: Vec<String> = sqlx::query_scalar(&format!(
        "SELECT filename FROM `{MIGRATIONS_TABLE}` WHERE plugin_name = ?",
    ))
    .bind(plugin_name)
    .fetch_all(db)
    .await
    .context("fetching applied plugin migrations")?;

    let applied_set: std::collections::HashSet<String> = applied.into_iter().collect();

    for file in &files {
        let filename = file
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();

        if applied_set.contains(&filename) {
            tracing::debug!("Plugin '{}': migration '{}' already applied, skipping.", plugin_name, filename);
            continue;
        }

        let sql = std::fs::read_to_string(file)
            .with_context(|| format!("reading migration file {:?}", file))?;

        // Validate that the migration only touches the plugin's own namespace and
        // execute the exact parsed statements (avoiding `;` split parser differentials).
        let validated_statements = validate_and_parse_migration_sql(plugin_name, &sql)?;

        tracing::info!("Applying migration '{}' for plugin '{}'", filename, plugin_name);
        for statement in validated_statements {
            sqlx::query(&statement)
                .execute(db)
                .await
                .with_context(|| {
                    format!(
                        "executing migration '{}' for plugin '{}': {}",
                        filename, plugin_name, statement
                    )
                })?;
        }

        // Record as applied
        sqlx::query(&format!(
            "INSERT INTO `{MIGRATIONS_TABLE}` (plugin_name, filename) VALUES (?, ?)"
        ))
        .bind(plugin_name)
        .bind(&filename)
        .execute(db)
        .await
        .with_context(|| format!("recording migration '{}' for plugin '{}'", filename, plugin_name))?;

        tracing::info!("Plugin '{}': applied migration '{}'.", plugin_name, filename);
    }

    Ok(())
}

/// Roll back all migrations for a plugin (called on uninstall).
/// Drops all tables in the `plugin_{name}_*` namespace.
///
/// This is intentionally destructive — the admin must confirm uninstall.
pub async fn rollback_plugin(db: &MySqlPool, plugin_name: &str) -> Result<()> {
    let prefix = format!("plugin_{}_", plugin_name.replace('-', "_").to_lowercase());

    // Find all tables matching this plugin's namespace
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name FROM information_schema.tables \
         WHERE table_schema = DATABASE() AND table_name LIKE ?",
    )
    .bind(format!("{}%", prefix))
    .fetch_all(db)
    .await
    .context("listing plugin tables for rollback")?;

    for table in &tables {
        // Validate the table name starts with the expected prefix before dropping
        if !table.to_lowercase().starts_with(&prefix) {
            tracing::warn!("Skipping unexpected table '{}' during plugin uninstall", table);
            continue;
        }
        sqlx::query(&format!("DROP TABLE IF EXISTS `{}`", table))
            .execute(db)
            .await
            .with_context(|| format!("dropping plugin table '{}'", table))?;
        tracing::info!("Dropped plugin table '{}'", table);
    }

    // Remove all migration records for this plugin
    sqlx::query(&format!(
        "DELETE FROM `{MIGRATIONS_TABLE}` WHERE plugin_name = ?"
    ))
    .bind(plugin_name)
    .execute(db)
    .await
    .context("removing plugin migration records")?;

    tracing::info!("Plugin '{}' fully uninstalled from database.", plugin_name);
    Ok(())
}

/// Validate that all SQL statements in a migration file are allowed DDL/seed
/// statements and only touch tables in the plugin's namespace.
fn validate_and_parse_migration_sql(plugin_name: &str, sql: &str) -> Result<Vec<String>> {
    use sqlparser::ast::Statement;
    use sqlparser::dialect::MySqlDialect;
    use sqlparser::parser::Parser;

    let prefix = format!("plugin_{}_", plugin_name.replace('-', "_").to_lowercase());
    let dialect = MySqlDialect {};

    let statements = Parser::parse_sql(&dialect, sql)
        .with_context(|| format!("parsing migration SQL for plugin '{}'", plugin_name))?;

    let mut validated = Vec::with_capacity(statements.len());

    for stmt in &statements {
        // Strict statement allowlist for migrations
        match stmt {
            Statement::CreateTable(_)
            | Statement::AlterTable { .. }
            | Statement::Drop { .. }
            | Statement::CreateIndex(_)
            | Statement::Insert(_) => {}
            _ => {
                anyhow::bail!(
                    "Plugin '{}' migration contains a disallowed SQL statement",
                    plugin_name
                );
            }
        }

        // Collect every table/relation referenced anywhere in the AST (including foreign keys & subqueries)
        let tables = super::db::extract_table_names(stmt);

        for name in tables {
            let lower = name.trim_matches('`').to_lowercase();
            if lower.contains('.') || !lower.starts_with(&prefix) {
                anyhow::bail!(
                    "Plugin '{}' migration references table '{}' outside its allowed namespace '{}*'",
                    plugin_name,
                    lower,
                    prefix
                );
            }
        }

        validated.push(stmt.to_string());
    }

    Ok(validated)
}

#[cfg(test)]
fn validate_migration_sql(plugin_name: &str, sql: &str) -> Result<()> {
    validate_and_parse_migration_sql(plugin_name, sql).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_migration_accepted() {
        validate_migration_sql(
            "analytics",
            "CREATE TABLE plugin_analytics_pageviews (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, path VARCHAR(255), ts DATETIME);",
        )
        .unwrap();
    }

    #[test]
    fn wrong_namespace_rejected() {
        let err = validate_migration_sql(
            "analytics",
            "CREATE TABLE posts_extra (foo INT);",
        )
        .unwrap_err();
        assert!(err.to_string().contains("posts_extra"));
    }
}
