use sqlx::MySqlPool;
use std::collections::HashSet;

pub struct PermissionService {
    db: MySqlPool,
}

impl PermissionService {
    pub fn new(db: MySqlPool) -> Self {
        Self { db }
    }

    /// Checks if a user has a specific permission.
    /// Returns true if the user is an Owner or has the required permission.
    pub async fn has_permission(
        &self,
        user_id: &str,
        object_type: &str,
        action_type: &str,
    ) -> bool {
        // 1. Check if user is an Owner (Owners have all permissions)
        let is_owner = sqlx::query!(
            r#"
            SELECT count(*) as count
            FROM roles_users ru
            JOIN roles r ON ru.role_id = r.id
            WHERE ru.user_id = ? AND r.name = 'Owner'
            "#,
            user_id
        )
        .fetch_one(&self.db)
        .await
        .map(|r| r.count > 0)
        .unwrap_or(false);

        if is_owner {
            return true;
        }

        // 2. Check for specific permission
        let has_perm = sqlx::query!(
            r#"
            SELECT count(*) as count
            FROM roles_users ru
            JOIN permissions_roles pr ON ru.role_id = pr.role_id
            JOIN permissions p ON pr.permission_id = p.id
            WHERE ru.user_id = ? AND p.object_type = ? AND p.action_type = ?
            "#,
            user_id,
            object_type,
            action_type
        )
        .fetch_one(&self.db)
        .await
        .map(|r| r.count > 0)
        .unwrap_or(false);

        has_perm
    }

    /// Gets all permissions for a user.
    pub async fn get_user_permissions(&self, user_id: &str) -> HashSet<String> {
        let perms = sqlx::query!(
            r#"
            SELECT DISTINCT p.object_type, p.action_type
            FROM roles_users ru
            JOIN permissions_roles pr ON ru.role_id = pr.role_id
            JOIN permissions p ON pr.permission_id = p.id
            WHERE ru.user_id = ?
            "#,
            user_id
        )
        .fetch_all(&self.db)
        .await
        .unwrap_or_default();

        perms.into_iter()
            .map(|r| format!("{}:{}", r.object_type, r.action_type))
            .collect()
    }
}
