use laravel::http::Request;
use laravel::model::create;
use laravel::str::Uuid;

use crate::models::AuditLog;

pub struct AuditEntry {
    pub agency_id: Option<Uuid>,
    pub actor_user_id: Option<Uuid>,
    pub action: String,
    pub target_type: String,
    pub target_id: Option<Uuid>,
    pub metadata_json: serde_json::Value,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
}

impl AuditEntry {
    pub fn from_request(
        request: Option<&Request>,
        agency_id: Option<Uuid>,
        actor_user_id: Option<Uuid>,
        action: impl Into<String>,
        target_type: impl Into<String>,
        target_id: Option<Uuid>,
        metadata_json: serde_json::Value,
    ) -> Self {
        Self {
            agency_id,
            actor_user_id,
            action: action.into(),
            target_type: target_type.into(),
            target_id,
            metadata_json,
            ip_address: request.map(|req| req.ip().to_string()),
            user_agent: request.and_then(|req| req.header("user-agent").map(str::to_owned)),
        }
    }
}

/// Appends an immutable record to `audit_logs`. When called inside `db::transaction`,
/// participates in the active transaction automatically.
pub async fn record_audit_log(entry: AuditEntry) -> laravel::Result<AuditLog> {
    create!(AuditLog {
        agency_id: entry.agency_id,
        actor_user_id: entry.actor_user_id,
        action: entry.action,
        target_type: entry.target_type,
        target_id: entry.target_id,
        metadata_json: entry.metadata_json,
        ip_address: entry.ip_address,
        user_agent: entry.user_agent,
    })
    .await
}
