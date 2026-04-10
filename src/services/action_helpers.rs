use crate::models::{ActionEvent, ActorType, ResourceType};
use sqlx::MySqlPool;

pub async fn record_post_action(
    db: &MySqlPool,
    post_id: &str,
    actor_id: &str,
    actor_type: ActorType,
    event: ActionEvent,
    post_title: Option<&str>,
) -> Result<(), sqlx::Error> {
    crate::services::action_service::record_action_with_name(
        db,
        post_id,
        ResourceType::Post,
        actor_id,
        actor_type,
        event,
        post_title,
    )
    .await
}

pub async fn record_user_action(
    db: &MySqlPool,
    user_id: &str,
    actor_id: &str,
    actor_type: ActorType,
    event: ActionEvent,
    user_name: Option<&str>,
) -> Result<(), sqlx::Error> {
    crate::services::action_service::record_action_with_name(
        db,
        user_id,
        ResourceType::User,
        actor_id,
        actor_type,
        event,
        user_name,
    )
    .await
}

pub async fn record_tag_action(
    db: &MySqlPool,
    tag_id: &str,
    actor_id: &str,
    actor_type: ActorType,
    event: ActionEvent,
    tag_name: Option<&str>,
) -> Result<(), sqlx::Error> {
    crate::services::action_service::record_action_with_name(
        db,
        tag_id,
        ResourceType::Tag,
        actor_id,
        actor_type,
        event,
        tag_name,
    )
    .await
}

pub async fn record_settings_action(
    db: &MySqlPool,
    key: &str,
    actor_id: &str,
    actor_type: ActorType,
    event: ActionEvent,
) -> Result<(), sqlx::Error> {
    crate::services::action_service::record_action(
        db,
        key,
        ResourceType::Settings,
        actor_id,
        actor_type,
        event,
        None,
    )
    .await
}

pub async fn record_offer_action(
    db: &MySqlPool,
    offer_id: &str,
    actor_id: &str,
    actor_type: ActorType,
    event: ActionEvent,
    offer_name: Option<&str>,
) -> Result<(), sqlx::Error> {
    crate::services::action_service::record_action_with_name(
        db,
        offer_id,
        ResourceType::Offer,
        actor_id,
        actor_type,
        event,
        offer_name,
    )
    .await
}

pub async fn record_tier_action(
    db: &MySqlPool,
    tier_id: &str,
    actor_id: &str,
    actor_type: ActorType,
    event: ActionEvent,
    tier_name: Option<&str>,
) -> Result<(), sqlx::Error> {
    crate::services::action_service::record_action_with_name(
        db,
        tier_id,
        ResourceType::Product,
        actor_id,
        actor_type,
        event,
        tier_name,
    )
    .await
}

pub async fn record_api_key_action(
    db: &MySqlPool,
    key_id: &str,
    actor_id: &str,
    actor_type: ActorType,
    event: ActionEvent,
    key_name: Option<&str>,
) -> Result<(), sqlx::Error> {
    crate::services::action_service::record_action_with_name(
        db,
        key_id,
        ResourceType::ApiKey,
        actor_id,
        actor_type,
        event,
        key_name,
    )
    .await
}

pub async fn record_integration_action(
    db: &MySqlPool,
    integration_id: &str,
    actor_id: &str,
    actor_type: ActorType,
    event: ActionEvent,
    integration_name: Option<&str>,
) -> Result<(), sqlx::Error> {
    crate::services::action_service::record_action_with_name(
        db,
        integration_id,
        ResourceType::Integration,
        actor_id,
        actor_type,
        event,
        integration_name,
    )
    .await
}
