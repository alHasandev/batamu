use laravel::http::{Download, header};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil;
use serde_json::json;

use crate::actions::audit::{AuditEntry, record_audit_log};
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{Agency, AgencyPolicy, User, VisitKind, VisitStatus};
use crate::services::reports::{AgencyReportFilters, ExportFormat, generate_agency_report_export};

#[laravel::query]
pub struct AgencyReportExportQuery {
    pub format: Option<String>,
    pub from: Option<civil::Date>,
    pub to: Option<civil::Date>,
    pub department_id: Option<Uuid>,
    pub location_id: Option<Uuid>,
    pub visit_kind: Option<VisitKind>,
    pub status: Option<VisitStatus>,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<AgencyReportExportQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;
    let agency = Agency::find(scoped.0).await?.or_abort(404)?;
    user.authorize(AgencyPolicy::view_reports, &agency).await?;

    let format = ExportFormat::parse_query(query.format.as_deref())?;
    let filters = AgencyReportFilters {
        from: query.from,
        to: query.to,
        department_id: query.department_id,
        location_id: query.location_id,
        visit_kind: query.visit_kind,
        status: query.status,
    };

    let artifact = generate_agency_report_export(&agency, &user, &filters, format).await?;

    record_audit_log(AuditEntry::from_request(
        Some(&request),
        Some(agency.id),
        Some(user.id),
        "report.exported",
        "agency",
        Some(agency.id),
        json!({
            "format": format.as_str(),
            "filename": artifact.filename,
            "row_count": artifact.row_count,
            "include_visitor_details": artifact.include_visitor_details,
            "from": artifact.period_from,
            "to": artifact.period_to,
            "department_id": filters.department_id,
            "location_id": filters.location_id,
            "visit_kind": filters.visit_kind,
            "status": filters.status,
        }),
    ))
    .await?;

    Ok(Download::new(artifact.filename, artifact.bytes)
        .content_type(artifact.content_type)
        .with_header(header::CACHE_CONTROL.as_str(), "no-store")
        .into_response())
}
