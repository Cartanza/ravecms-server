use crate::models::{CartanzaForm, CartanzaFormEntry};
use serde::{Deserialize, Serialize};
use sqlx::mysql::MySqlPool;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormEntryWithForm {
    pub id: String,
    pub forms_id: String,
    pub form_name: Option<String>,
    pub member_id: Option<String>,
    pub email: Option<String>,
    pub content: serde_json::Value,
    pub created_at: chrono::NaiveDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormEntryDetail {
    pub id: String,
    pub forms_id: String,
    pub form_name: Option<String>,
    pub form_code: Option<String>,
    pub form_type: Option<String>,
    pub member_id: Option<String>,
    pub email: Option<String>,
    pub content: serde_json::Value,
    pub created_at: chrono::NaiveDateTime,
}

pub struct FormService {
    db: MySqlPool,
}

impl FormService {
    pub fn new(db: MySqlPool) -> Self {
        Self { db }
    }

    #[allow(dead_code)]
    pub async fn get_form_count(&self) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar!(r#"SELECT COUNT(*) as "count!: i64" FROM cartanza_forms"#)
            .fetch_one(&self.db)
            .await
            .map(|c| c)
    }

    #[allow(dead_code)]
    pub async fn get_entry_count(&self) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar!(r#"SELECT COUNT(*) as "count!: i64" FROM cartanza_form_entries"#)
            .fetch_one(&self.db)
            .await
            .map(|c| c)
    }

    pub async fn get_forms(&self, limit: i32) -> Result<Vec<CartanzaForm>, sqlx::Error> {
        sqlx::query_as!(
            CartanzaForm,
            r#"
            SELECT id, name, code, design, created_at, updated_at, status, type as "type"
            FROM cartanza_forms
            ORDER BY created_at DESC
            LIMIT ?
            "#,
            limit
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_all_forms(&self) -> Result<Vec<CartanzaForm>, sqlx::Error> {
        sqlx::query_as::<_, CartanzaForm>("SELECT * FROM cartanza_forms")
            .fetch_all(&self.db)
            .await
    }

    pub async fn get_form_by_id(&self, id: &str) -> Result<Option<CartanzaForm>, sqlx::Error> {
        sqlx::query_as!(
            CartanzaForm,
            r#"
            SELECT id, name, code, design as "design: serde_json::Value", created_at, updated_at, status, type as "type"
            FROM cartanza_forms
            WHERE id = ?
            "#,
            id
        )
        .fetch_optional(&self.db)
        .await
    }

    pub async fn get_form_by_id_raw(&self, id: &str) -> Result<Option<CartanzaForm>, sqlx::Error> {
        sqlx::query_as::<_, CartanzaForm>("SELECT * FROM cartanza_forms WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.db)
            .await
    }

    pub async fn get_entry_count_for_form(&self, form_id: &str) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar!(
            r#"SELECT COUNT(*) as "count!: i64" FROM cartanza_form_entries WHERE forms_id = ?"#,
            form_id
        )
        .fetch_one(&self.db)
        .await
        .map(|c| c)
    }

    pub async fn get_all_entries(&self, limit: i32) -> Result<Vec<FormEntryWithForm>, sqlx::Error> {
        sqlx::query_as!(
            FormEntryWithForm,
            r#"
            SELECT e.id as "id!", e.forms_id as "forms_id!", f.name as form_name, e.member_id, e.email, 
                   e.content as "content!: serde_json::Value", e.created_at as "created_at!"
            FROM cartanza_form_entries e
            LEFT JOIN cartanza_forms f ON e.forms_id = f.id
            ORDER BY e.created_at DESC
            LIMIT ?
            "#,
            limit
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_entries_for_form(&self, form_id: &str, limit: i32) -> Result<Vec<CartanzaFormEntry>, sqlx::Error> {
        sqlx::query_as!(
            CartanzaFormEntry,
            r#"
            SELECT id as "id!", forms_id as "forms_id!", member_id, email, content as "content!: serde_json::Value", created_at as "created_at!"
            FROM cartanza_form_entries
            WHERE forms_id = ?
            ORDER BY created_at DESC
            LIMIT ?
            "#,
            form_id,
            limit
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_entry_by_id(&self, id: &str) -> Result<Option<FormEntryDetail>, sqlx::Error> {
        sqlx::query_as!(
            FormEntryDetail,
            r#"
            SELECT e.id as "id!", e.forms_id as "forms_id!", f.name as form_name, f.code as form_code, f.type as form_type,
                   e.member_id, e.email, e.content as "content!: serde_json::Value", e.created_at as "created_at!"
            FROM cartanza_form_entries e
            LEFT JOIN cartanza_forms f ON e.forms_id = f.id
            WHERE e.id = ?
            "#,
            id
        )
        .fetch_optional(&self.db)
        .await
    }

    pub async fn create_form(&self, name: String, code: String, r#type: Option<String>, status: Option<String>, design: serde_json::Value) -> Result<String, sqlx::Error> {
        let id = uuid::Uuid::new_v4().to_string().replace("-", "").chars().take(24).collect::<String>();
        let now = chrono::Utc::now().naive_utc();

        sqlx::query!(
            "INSERT INTO cartanza_forms (id, code, name, type, status, design, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            id, code, name, r#type, status, design, now, now
        )
        .execute(&self.db)
        .await?;

        Ok(id)
    }

    pub async fn update_form(&self, id: &str, name: String, code: String, r#type: String, status: String, design: serde_json::Value) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "UPDATE cartanza_forms SET name = ?, code = ?, type = ?, status = ?, design = ?, updated_at = NOW() WHERE id = ?",
            name, code, r#type, status, design, id
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    pub async fn delete_form(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM cartanza_forms WHERE id = ?")
            .bind(id)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    pub async fn delete_entry(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM cartanza_form_entries WHERE id = ?")
            .bind(id)
            .execute(&self.db)
            .await?;
        Ok(())
    }
}
