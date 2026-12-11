use std::collections::HashMap;

use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::models::{Agency, AuditLog, AuditLogPolicy, User};

#[laravel::query]
pub struct AuditLogFilters {
    pub agency_id: Option<Uuid>,
    pub action: Option<String>,
    pub target_type: Option<String>,
    pub search: Option<String>,
    pub limit: Option<u64>,
}

#[derive(Serialize)]
pub struct AuditLogView {
    pub id: Uuid,
    pub agency_id: Option<Uuid>,
    pub agency_name: Option<String>,
    pub agency_short_name: Option<String>,
    pub actor_user_id: Option<Uuid>,
    pub actor_name: Option<String>,
    pub action: String,
    pub target_type: String,
    pub target_id: Option<Uuid>,
    pub metadata_json: serde_json::Value,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: Timestamp,
}

#[derive(Serialize)]
pub struct AuditLogListResponse {
    pub data: Vec<AuditLogView>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filters): Query<AuditLogFilters>,
) -> laravel::Result<Json<AuditLogListResponse>> {
    user.authorize(AuditLogPolicy::view_parent, ()).await?;

    let action_filter = filters.action.as_deref().map(str::trim).filter(|v| !v.is_empty());
    let target_filter = filters.target_type.as_deref().map(str::trim).filter(|v| !v.is_empty());
    let search = filters.search.as_deref().map(str::trim).filter(|v| !v.is_empty());
    let limit = filters.limit.unwrap_or(50).clamp(1, 200);

    let logs = AuditLog::query()
        .when_some(filters.agency_id, |q, ag_id| {
            q.filter(AuditLog::agency_id.eq(Some(ag_id)))
        })
        .when_some(action_filter, |q, act| q.filter(AuditLog::action.contains(act)))
        .when_some(target_filter, |q, tt| q.filter(AuditLog::target_type.eq(tt)))
        .when_some(search, |q, term| {
            q.filter(AuditLog::action.contains(term) | AuditLog::target_type.contains(term))
        })
        .latest(AuditLog::created_at)
        .order_by(AuditLog::id.desc())
        .limit(limit)
        .get()
        .await?;

    let agency_ids: Vec<Uuid> = logs.iter().filter_map(|l| l.agency_id).collect();
    let actor_ids: Vec<Uuid> = logs.iter().filter_map(|l| l.actor_user_id).collect();

    let agency_map: HashMap<Uuid, (String, String)> = if agency_ids.is_empty() {
        HashMap::new()
    } else {
        Agency::query()
            .filter(Agency::id.is_in(&agency_ids))
            .get()
            .await?
            .into_iter()
            .map(|a| (a.id, (a.name, a.short_name)))
            .collect()
    };

    let actor_map: HashMap<Uuid, String> = if actor_ids.is_empty() {
        HashMap::new()
    } else {
        User::query()
            .filter(User::id.is_in(&actor_ids))
            .get()
            .await?
            .into_iter()
            .map(|u| (u.id, u.full_name))
            .collect()
    };

    let data = logs
        .into_iter()
        .map(|log| {
            let ag = log.agency_id.and_then(|id| agency_map.get(&id));
            let actor_name = log.actor_user_id.and_then(|id| actor_map.get(&id)).cloned();
            AuditLogView {
                id: log.id,
                agency_id: log.agency_id,
                agency_name: ag.map(|v| v.0.clone()),
                agency_short_name: ag.map(|v| v.1.clone()),
                actor_user_id: log.actor_user_id,
                actor_name,
                action: log.action,
                target_type: log.target_type,
                target_id: log.target_id,
                metadata_json: log.metadata_json,
                ip_address: log.ip_address,
                user_agent: log.user_agent,
                created_at: log.created_at,
            }
        })
        .collect();

    Ok(Json(AuditLogListResponse { data }))
}
