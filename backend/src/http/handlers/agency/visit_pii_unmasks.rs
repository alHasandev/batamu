use laravel::db;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::{InvalidInput, ValidRequest};
use serde::Serialize;
use serde_json::json;

use crate::actions::audit::{AuditEntry, record_audit_log};
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{IdDocType, User, Visit, VisitPolicy};
use crate::services::pii::PiiCipher;

#[laravel::input]
#[validate(anyone)]
pub struct UnmaskPiiInput {
    #[validate(max_length(500))]
    pub reason: Option<String>,
}

#[derive(Serialize)]
pub struct UnmaskedVisitPiiView {
    pub visit_id: Uuid,
    pub visit_code: String,
    pub visitor_phone: Option<String>,
    pub id_doc_type: Option<IdDocType>,
    pub id_doc_number: Option<String>,
    pub audit_log_id: Uuid,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(visit_id): Params<Uuid>,
    input: ValidRequest<UnmaskPiiInput>,
) -> laravel::Result<Json<UnmaskedVisitPiiView>> {
    let visit = Visit::find(visit_id).await?.or_abort(404)?;
    user.authorize(VisitPolicy::unmask_pii, &visit).await?;

    let scoped = input.request().extension::<ScopedAgency>().or_abort(403)?;
    laravel::abort_if(visit.agency_id != scoped.0, 404)?;

    if visit.anonymized_at.is_some() {
        laravel::abort!(
            409,
            "Data PII kunjungan ini telah dianonimkan sesuai kebijakan retensi UU PDP."
        );
    }

    let clean_reason = input
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|val| !val.is_empty())
        .map(str::to_owned);
    let Some(reason) = clean_reason else {
        return Err(InvalidInput::new()
            .with("reason", "Alasan pembukaan PII wajib diisi untuk pencatatan Audit Log.")
            .into());
    };

    let cipher = PiiCipher::from_config()?;
    let req = input.request();

    let result = db::transaction(async |_| {
        let visitor_phone = cipher.decrypt_optional(visit.visitor_phone_enc.as_deref())?;
        let id_doc_number = cipher.decrypt_optional(visit.id_doc_number_enc.as_deref())?;

        let audit_log = record_audit_log(AuditEntry::from_request(
            Some(req),
            Some(visit.agency_id),
            Some(user.id),
            "visit.pii_unmasked",
            "visit",
            Some(visit.id),
            json!({
                "visit_code": visit.visit_code,
                "reason": reason,
            }),
        ))
        .await?;

        Ok::<_, laravel::Error>(UnmaskedVisitPiiView {
            visit_id: visit.id,
            visit_code: visit.visit_code.clone(),
            visitor_phone,
            id_doc_type: visit.id_doc_type,
            id_doc_number,
            audit_log_id: audit_log.id,
        })
    })
    .await?;

    Ok(Json(result))
}
