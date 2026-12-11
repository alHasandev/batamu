use laravel::db;
use laravel::http::UploadedFile;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::ToSpan;
use laravel::validation::ValidRequest;
use serde::Serialize;
use serde_json::json;

use crate::actions::audit::{AuditEntry, record_audit_log};
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{User, Visit, VisitPolicy};
use crate::services::storage::{
    AttachmentKind, delete_if_present, protected_download, store_visit_attachment, temporary_signed_url,
};

#[laravel::query]
pub struct AttachmentQuery {
    pub mode: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct UploadAttachmentInput {
    #[validate(required, file)]
    pub file: UploadedFile,
}

#[derive(Serialize)]
pub struct AttachmentUploadedResponse {
    pub visit_id: Uuid,
    pub kind: String,
    pub object_key: String,
}

#[derive(Serialize)]
pub struct SignedAttachmentUrlResponse {
    pub visit_id: Uuid,
    pub kind: String,
    pub url: String,
    pub expires_in_seconds: u64,
}

fn parse_kind(raw: &str) -> laravel::Result<AttachmentKind> {
    match raw {
        "photo" => Ok(AttachmentKind::VisitPhoto),
        "letter" => Ok(AttachmentKind::VisitLetter),
        _ => laravel::abort!(404, "Jenis berkas tidak dikenal."),
    }
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params((visit_id, kind_raw)): Params<(Uuid, String)>,
    input: ValidRequest<UploadAttachmentInput>,
) -> laravel::Result<Json<AttachmentUploadedResponse>> {
    let kind = parse_kind(&kind_raw)?;
    let mut visit = Visit::find(visit_id).await?.or_abort(404)?;
    user.authorize(VisitPolicy::check_in_out, &visit).await?;

    let scoped = input.request().extension::<ScopedAgency>().or_abort(403)?;
    laravel::abort_if(visit.agency_id != scoped.0, 404)?;

    let previous_key = match kind {
        AttachmentKind::VisitPhoto => visit.photo_object_key.clone(),
        AttachmentKind::VisitLetter => visit.letter_object_key.clone(),
        AttachmentKind::AgencyLogo => unreachable!(),
    };

    let object_key = store_visit_attachment(visit.agency_id, visit.id, kind, &input.file, "file").await?;

    let req = input.request();
    db::transaction(async |_| {
        match kind {
            AttachmentKind::VisitPhoto => {
                update!(visit {
                    photo_object_key: Some(object_key.clone())
                })
                .await?;
            }
            AttachmentKind::VisitLetter => {
                update!(visit {
                    letter_object_key: Some(object_key.clone())
                })
                .await?;
            }
            AttachmentKind::AgencyLogo => unreachable!(),
        }

        record_audit_log(AuditEntry::from_request(
            Some(req),
            Some(visit.agency_id),
            Some(user.id),
            "visit.attachment_uploaded",
            "visit",
            Some(visit.id),
            json!({ "kind": kind_raw, "object_key": object_key }),
        ))
        .await?;

        Ok::<_, laravel::Error>(())
    })
    .await?;

    if let Some(old_key) = previous_key.filter(|k| k != &object_key) {
        let _ = delete_if_present(Some(&old_key)).await;
    }

    Ok(Json(AttachmentUploadedResponse {
        visit_id: visit.id,
        kind: kind_raw,
        object_key,
    }))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    Params((visit_id, kind_raw)): Params<(Uuid, String)>,
    Query(query): Query<AttachmentQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let kind = parse_kind(&kind_raw)?;
    let visit = Visit::find(visit_id).await?.or_abort(404)?;
    user.authorize(VisitPolicy::view_attachment, &visit).await?;

    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;
    laravel::abort_if(visit.agency_id != scoped.0, 404)?;

    let object_key = match kind {
        AttachmentKind::VisitPhoto => visit.photo_object_key.as_deref(),
        AttachmentKind::VisitLetter => visit.letter_object_key.as_deref(),
        AttachmentKind::AgencyLogo => unreachable!(),
    }
    .or_abort(404)?;

    if query.mode.as_deref() == Some("signed") {
        let url = temporary_signed_url(scoped.0, object_key, 5.minutes().into()).await?;
        return Ok(Json(SignedAttachmentUrlResponse {
            visit_id: visit.id,
            kind: kind_raw,
            url,
            expires_in_seconds: 300,
        })
        .into_response());
    }

    Ok(protected_download(scoped.0, object_key)?.into_response())
}
