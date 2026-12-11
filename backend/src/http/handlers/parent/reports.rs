use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil;

use crate::models::{AgencyPolicy, User};
use crate::services::reports::{
    ParentIkmReport, ParentReportFilters, ParentReportOverview, build_parent_ikm_report, build_parent_report_overview,
};

#[laravel::query]
pub struct ParentReportQuery {
    pub from: Option<civil::Date>,
    pub to: Option<civil::Date>,
    pub agency_id: Option<Uuid>,
}

pub async fn overview(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<ParentReportQuery>,
) -> laravel::Result<Json<ParentReportOverview>> {
    user.authorize(AgencyPolicy::view_any, ()).await?;

    let filters = ParentReportFilters {
        from: query.from,
        to: query.to,
        agency_id: query.agency_id,
    };
    let report = build_parent_report_overview(&filters).await?;

    Ok(Json(report))
}

pub async fn ikm(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<ParentReportQuery>,
) -> laravel::Result<Json<ParentIkmReport>> {
    user.authorize(AgencyPolicy::view_any, ()).await?;

    let filters = ParentReportFilters {
        from: query.from,
        to: query.to,
        agency_id: query.agency_id,
    };
    let report = build_parent_ikm_report(&filters).await?;

    Ok(Json(report))
}
