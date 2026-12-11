use laravel::prelude::*;
use serde::Serialize;

use crate::http::handlers::public::{PublicAgencySummary, PublicDepartmentItem, PublicHostItem, PublicLocationItem};
use crate::models::{Agency, Department, Location, User, UserRole};
use crate::services::storage::protected_download;

#[laravel::query]
pub struct PublicAgencyQuery {
    pub q: Option<String>,
}

#[derive(Serialize)]
pub struct PublicAgencyListResponse {
    pub data: Vec<PublicAgencySummary>,
}

#[derive(Serialize)]
pub struct PublicAgencyDetailResponse {
    pub agency: PublicAgencySummary,
    pub departments: Vec<PublicDepartmentItem>,
    pub locations: Vec<PublicLocationItem>,
    pub hosts: Vec<PublicHostItem>,
}

pub async fn index(Query(query): Query<PublicAgencyQuery>) -> laravel::Result<Json<PublicAgencyListResponse>> {
    let search = query.q.as_deref().map(str::trim).filter(|val| !val.is_empty());

    let agencies = Agency::query()
        .filter(Agency::is_active.eq(true))
        .when_some(search, |q, term| {
            q.filter(Agency::name.contains(term) | Agency::short_name.contains(term) | Agency::slug.contains(term))
        })
        .order_by(Agency::name.asc())
        .get()
        .await?;

    let data = agencies.into_iter().map(PublicAgencySummary::from).collect();
    Ok(Json(PublicAgencyListResponse { data }))
}

pub async fn show(Params(slug): Params<String>) -> laravel::Result<Json<PublicAgencyDetailResponse>> {
    let clean_slug = slug.trim().to_lowercase();
    let agency = Agency::query()
        .filter(Agency::slug.eq(&clean_slug) & Agency::is_active.eq(true))
        .first()
        .await?
        .or_abort(404)?;

    let departments = Department::query()
        .filter(Department::agency_id.eq(agency.id) & Department::is_active.eq(true))
        .order_by(Department::name.asc())
        .get()
        .await?
        .into_iter()
        .map(PublicDepartmentItem::from)
        .collect();

    let locations = Location::query()
        .filter(Location::agency_id.eq(agency.id) & Location::is_active.eq(true))
        .order_by(Location::name.asc())
        .get()
        .await?
        .into_iter()
        .map(PublicLocationItem::from)
        .collect();

    let hosts = User::query()
        .filter(
            User::agency_id.eq(Some(agency.id))
                & User::is_active.eq(true)
                & User::role.is_in([UserRole::ApproverHost, UserRole::AgencyAdmin]),
        )
        .order_by(User::full_name.asc())
        .get()
        .await?
        .into_iter()
        .map(PublicHostItem::from)
        .collect();

    Ok(Json(PublicAgencyDetailResponse {
        agency: PublicAgencySummary::from(agency),
        departments,
        locations,
        hosts,
    }))
}

pub async fn logo(Params(slug): Params<String>) -> laravel::Result<Response> {
    let clean_slug = slug.trim().to_lowercase();
    let agency = Agency::query()
        .filter(Agency::slug.eq(&clean_slug) & Agency::is_active.eq(true))
        .first()
        .await?
        .or_abort(404)?;

    let key = agency
        .logo_object_key
        .as_deref()
        .filter(|k| !k.trim().is_empty())
        .or_abort(404)?;
    Ok(protected_download(agency.id, key)?.into_response())
}
