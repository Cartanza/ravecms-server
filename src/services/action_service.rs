use crate::models::{ActionEvent, ActorType, ResourceType};
use rand::Rng;
use sqlx::MySqlPool;

fn generate_object_id() -> String {
    let now = chrono::Utc::now().timestamp() as u32;
    let mut bytes = [0u8; 12];
    bytes[0..4].copy_from_slice(&now.to_be_bytes());

    let mut rng = rand::thread_rng();
    rng.fill(&mut bytes[4..]);

    data_encoding::HEXLOWER.encode(&bytes)
}

pub async fn record_action(
    db: &MySqlPool,
    resource_id: &str,
    resource_type: ResourceType,
    actor_id: &str,
    actor_type: ActorType,
    event: ActionEvent,
    context: Option<serde_json::Value>,
) -> Result<(), sqlx::Error> {
    let id = generate_object_id();

    let action = crate::models::Action {
        id: id.clone(),
        resource_id: resource_id.to_string(),
        resource_type: resource_type.as_str().to_string(),
        actor_id: actor_id.to_string(),
        actor_type: actor_type.as_str().to_string(),
        event: event.as_str().to_string(),
        context,
        created_at: None,
    };

    sqlx::query!(
        r#"
        INSERT INTO actions (id, resource_id, resource_type, actor_id, actor_type, event, context, created_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, NOW())
        "#,
        action.id,
        action.resource_id,
        action.resource_type,
        action.actor_id,
        action.actor_type,
        action.event,
        action.context
    )
    .execute(db)
    .await?;

    Ok(())
}

pub async fn record_action_with_name(
    db: &MySqlPool,
    resource_id: &str,
    resource_type: ResourceType,
    actor_id: &str,
    actor_type: ActorType,
    event: ActionEvent,
    resource_name: Option<&str>,
) -> Result<(), sqlx::Error> {
    let context = resource_name.map(|name| {
        serde_json::json!({
            "action_name": event.as_str(),
            "primary_name": name
        })
    });

    record_action(
        db,
        resource_id,
        resource_type,
        actor_id,
        actor_type,
        event,
        context,
    )
    .await
}
