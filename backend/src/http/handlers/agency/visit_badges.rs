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
    issue(&user, vec![id], false).await
}

#[laravel::input]
#[validate(authenticated)]
pub struct BatchInput {
    pub visit_ids: Vec<Uuid>,
}

pub async fn batch(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<BatchInput>,
) -> laravel::Result<Response> {
    let ids = input.visit_ids;
    laravel::abort_if(
        ids.is_empty() || ids.len() > 50 || ids.iter().collect::<std::collections::HashSet<_>>().len() != ids.len(),
        422,
    )?;
    issue(&user, ids, true).await
}

async fn checked_visit(user: &User, id: Uuid) -> laravel::Result<Visit> {
    let visit = Visit::find(id).await?.or_abort(404)?;
    user.authorize(VisitPolicy::check_in_out, &visit).await?;
    laravel::abort_if(visit.status != VisitStatus::CheckedIn, 409)?;
    Ok(visit)
}

async fn issue(user: &User, ids: Vec<Uuid>, batch: bool) -> laravel::Result<Response> {
    for &id in &ids {
        checked_visit(user, id).await?;
    }
    let token = pii::generate_tracking_token().ok().or_abort(500)?;
    cache::put(&key(&token), &(ids, user.id, batch), 2.minutes()).await?;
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
    let (ids, issuer, batch) = cache::pull::<(Vec<Uuid>, Uuid, bool)>(&key(&token))
        .await?
        .or_abort(404)?;
    let user = User::find(issuer).await?.or_abort(404)?;
    let mut cards = Vec::with_capacity(ids.len());
    let mut has_photo = false;
    let mut departments = std::collections::HashMap::new();
    let agency = Agency::find(user.agency_id.or_abort(403)?).await?.or_abort(404)?;
    let tz = resolve_timezone(&agency.operating_hours_json);
    let logo = image(agency.id, agency.logo_object_key.as_deref(), "logo")
        .await
        .unwrap_or_default();
    for id in &ids {
        let visit = checked_visit(&user, *id).await?;
        laravel::abort_if(visit.agency_id != agency.id, 403)?;
        if !departments.contains_key(&visit.department_id) {
            let department = Department::find(visit.department_id).await?.or_abort(404)?;
            departments.insert(visit.department_id, escape_html(&department.name));
        }
        let start = visit.checked_in_at.or_abort(409)?.in_tz(&tz).ok().or_abort(500)?;
        let photo = image(agency.id, visit.photo_object_key.as_deref(), "photo")
            .await
            .unwrap_or_default();
        has_photo |= !photo.is_empty();
        cards.push(format!(
            include_str!("visit_badge_card.html"),
            logo = logo,
            photo = photo,
            agency = escape_html(&agency.name),
            name = escape_html(&visit.visitor_name),
            origin = escape_html(visit.visitor_origin.as_deref().unwrap_or("—")),
            department = departments[&visit.department_id],
            date = start.format("%d-%m-%Y %H:%M"),
            code = escape_html(&visit.visit_code),
            badge = escape_html(visit.visitor_badge_number.as_deref().unwrap_or("")),
            qr = qr::render_svg(&qr::build_visit_qr_payload(&visit.visit_code))?
        ));
    }
    let toggle = if has_photo {
        r#"<label><input type="checkbox" checked onchange="document.querySelectorAll('.photo').forEach(img => img.hidden=!this.checked)"> Sertakan foto</label>"#
    } else {
        ""
    };
    let html = format!(
        include_str!("visit_badge.html"),
        styles = include_str!("visit_badge.css"),
        layout = include_str!("visit_badge.js"),
        mode = if batch { "batch" } else { "single" },
        cards = cards.concat(),
        toggle = toggle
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
