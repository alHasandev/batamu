use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil;

use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{Agency, AgencyPolicy, User, VisitKind, VisitStatus};
use crate::services::reports::{
    AgencyIkmReport, AgencyReportFilters, AgencyReportSummary, build_agency_ikm_report, build_agency_report_summary,
};

#[laravel::query]
pub struct AgencyReportQuery {
    pub from: Option<civil::Date>,
    pub to: Option<civil::Date>,
    pub department_id: Option<Uuid>,
    pub location_id: Option<Uuid>,
    pub visit_kind: Option<VisitKind>,
    pub status: Option<VisitStatus>,
}

impl From<AgencyReportQuery> for AgencyReportFilters {
    fn from(query: AgencyReportQuery) -> Self {
        Self {
            from: query.from,
            to: query.to,
            department_id: query.department_id,
            location_id: query.location_id,
            visit_kind: query.visit_kind,
            status: query.status,
            search: None,
        }
    }
}

pub async fn summary(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<AgencyReportQuery>,
    request: Request,
) -> laravel::Result<Json<AgencyReportSummary>> {
    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;
    let agency = Agency::find(scoped.0).await?.or_abort(404)?;
    user.authorize(AgencyPolicy::view_reports, &agency).await?;

    let filters = AgencyReportFilters::from(query);
    let report = build_agency_report_summary(&agency, &filters).await?;

    Ok(Json(report))
}

pub async fn ikm(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<AgencyReportQuery>,
    request: Request,
) -> laravel::Result<Json<AgencyIkmReport>> {
    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;
    let agency = Agency::find(scoped.0).await?.or_abort(404)?;
    user.authorize(AgencyPolicy::view_reports, &agency).await?;

    let filters = AgencyReportFilters::from(query);
    let report = build_agency_ikm_report(&agency, &filters).await?;

    Ok(Json(report))
}
