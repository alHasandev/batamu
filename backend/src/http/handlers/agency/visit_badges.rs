use crate::domain::schedule::resolve_timezone;
use crate::http::handlers::public::visit_qr_passes::escape_html;
use crate::models::{Agency, Department, User, Visit, VisitPolicy, VisitStatus};
use crate::services::{pii, qr, storage};
use base64::{Engine, engine::general_purpose::STANDARD};
use laravel::{
    cache,
    http::header,
    prelude::*,
    str::Uuid,
    time::{Dates, ToSpan},
    view::Html,
};
use serde_json::json;

fn key(token: &str) -> String {
    format!("badge:{}", pii::hash_tracking_token(token))
}

pub async fn store(Authenticated(user): Authenticated<User>, Params(id): Params<Uuid>) -> laravel::Result<Response> {
    let visit = Visit::find(id).await?.or_abort(404)?;
    user.authorize(VisitPolicy::check_in_out, &visit).await?;
    laravel::abort_if(visit.status != VisitStatus::CheckedIn, 409)?;
    let token = pii::generate_tracking_token().ok().or_abort(500)?;
    cache::put(&key(&token), &(id, user.id), 2.minutes()).await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(json!({"token":token}))).into_response())
}

async fn image(agency: Uuid, object: Option<&str>, class: &str) -> Option<String> {
    let path = object.filter(|p| storage::is_scoped_to_agency(p, agency))?;
    let mime = match path.rsplit('.').next()? {
        "jpg" | "jpeg" => "jpeg",
        "png" => "png",
        "webp" => "webp",
        _ => return None,
    };
    let data = storage::disk().ok()?.get(path).await.ok()?;
    Some(format!(
        r#"<img class="{class}" alt="" src="data:image/{mime};base64,{}">"#,
        STANDARD.encode(data)
    ))
}

pub async fn show(Params(token): Params<String>) -> laravel::Result<Response> {
    let (id, issuer) = cache::pull::<(Uuid, Uuid)>(&key(&token)).await?.or_abort(404)?;
    let visit = Visit::find(id).await?.or_abort(404)?;
    let user = User::find(issuer).await?.or_abort(404)?;
    user.authorize(VisitPolicy::check_in_out, &visit).await?;
    laravel::abort_if(visit.status != VisitStatus::CheckedIn, 409)?;
    let agency = Agency::find(visit.agency_id).await?.or_abort(404)?;
    let department = Department::find(visit.department_id).await?.or_abort(404)?;
    let tz = resolve_timezone(&agency.operating_hours_json);
    let start = visit.checked_in_at.or_abort(409)?.in_tz(&tz).ok().or_abort(500)?;
    let logo = image(agency.id, agency.logo_object_key.as_deref(), "logo")
        .await
        .unwrap_or_default();
    let photo = image(agency.id, visit.photo_object_key.as_deref(), "photo")
        .await
        .unwrap_or_default();
    let toggle = if photo.is_empty() {
        ""
    } else {
        r#"<label><input type="checkbox" checked onchange="document.querySelector('.photo').hidden=!this.checked"> Sertakan foto</label>"#
    };
    let html = format!(
        include_str!("visit_badge.html"),
        logo = logo,
        photo = photo,
        toggle = toggle,
        agency = escape_html(&agency.name),
        name = escape_html(&visit.visitor_name),
        origin = escape_html(visit.visitor_origin.as_deref().unwrap_or("—")),
        department = escape_html(&department.name),
        date = start.format("%d-%m-%Y %H:%M"),
        code = escape_html(&visit.visit_code),
        badge = escape_html(visit.visitor_badge_number.as_deref().unwrap_or("")),
        qr = qr::render_svg(&qr::build_visit_qr_payload(&visit.visit_code))?
    );
    Ok((
        [
            (header::CACHE_CONTROL, "private, no-store"),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        Html::raw(html),
    )
        .into_response())
}
