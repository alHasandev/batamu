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
    pub page: Option<u32>,
    pub search: Option<String>,
    pub format: Option<String>,
    pub from: Option<civil::Date>,
    pub to: Option<civil::Date>,
    pub department_id: Option<Uuid>,
    pub location_id: Option<Uuid>,
    pub visit_kind: Option<VisitKind>,
    pub status: Option<VisitStatus>,
}

pub async fn logbook(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<AgencyReportExportQuery>,
    request: Request,
) -> laravel::Result<Json<serde_json::Value>> {
    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;
    let agency = Agency::find(scoped.0).await?.or_abort(404)?;
    user.authorize(AgencyPolicy::view_reports, &agency).await?;
    (user.role == crate::models::UserRole::AgencyAdmin)
        .then_some(())
        .or_abort(403)?;
    let page = query.page.unwrap_or(1).max(1);
    Ok(Json(
        crate::services::reports::logbook_page(&agency, &query.filters(), page).await?,
    ))
}

impl AgencyReportExportQuery {
    fn filters(self) -> AgencyReportFilters {
        AgencyReportFilters {
            from: self.from,
            to: self.to,
            department_id: self.department_id,
            location_id: self.location_id,
            visit_kind: self.visit_kind,
            status: self.status,
            search: self.search,
        }
    }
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
    let mut filters = query.filters();
    if user.role != crate::models::UserRole::AgencyAdmin {
        filters.search = None;
    }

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
