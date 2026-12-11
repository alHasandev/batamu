use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::{Dates, Timestamp, ToSpan, civil};
use laravel::validation::{InvalidInput, Sometimes, ValidRequest};
use serde::Serialize;
use serde_json::json;

use crate::actions::audit::{AuditEntry, record_audit_log};
use crate::actions::visits::ensure_location_in_agency;
use crate::domain::schedule::resolve_timezone;
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{Agency, Location, MeetingRoom, MeetingRoomPolicy, User, Visit, VisitStatus};

#[laravel::query]
pub struct MeetingRoomFilters {
    pub location_id: Option<Uuid>,
    pub active_only: Option<bool>,
}

#[laravel::query]
pub struct RoomAvailabilityQuery {
    pub date: Option<civil::Date>,
    pub location_id: Option<Uuid>,
}

#[laravel::input]
#[validate(anyone)]
pub struct StoreMeetingRoomInput {
    #[validate(required)]
    pub location_id: Uuid,
    #[validate(required, max_length(150))]
    pub name: String,
    #[validate(required, max_length(40))]
    pub code: String,
    #[validate(max_length(80))]
    pub floor_label: Option<String>,
    #[validate(min_value(1), max_value(2000))]
    pub capacity: Option<i32>,
    #[serde(default)]
    pub facilities: Vec<String>,
    pub is_vip_only: Option<bool>,
    pub is_active: Option<bool>,
}

#[laravel::input]
#[validate(anyone)]
pub struct UpdateMeetingRoomInput {
    pub location_id: Sometimes<Uuid>,
    #[validate(required, max_length(150))]
    pub name: Sometimes<String>,
    #[validate(required, max_length(40))]
    pub code: Sometimes<String>,
    #[validate(max_length(80))]
    pub floor_label: Sometimes<Option<String>>,
    #[validate(min_value(1), max_value(2000))]
    pub capacity: Sometimes<i32>,
    pub facilities: Sometimes<Vec<String>>,
    pub is_vip_only: Sometimes<bool>,
    pub is_active: Sometimes<bool>,
}

#[derive(Serialize)]
pub struct MeetingRoomView {
    pub id: Uuid,
    pub agency_id: Uuid,
    pub location_id: Uuid,
    pub location_name: Option<String>,
    pub name: String,
    pub code: String,
    pub floor_label: Option<String>,
    pub capacity: i32,
    pub facilities: Vec<String>,
    pub is_vip_only: bool,
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

fn parse_facilities(val: &serde_json::Value) -> Vec<String> {
    val.as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    item.as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn normalize_facilities(raw: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for item in raw {
        let clean = item.trim();
        if !clean.is_empty() && !out.iter().any(|existing: &String| existing.eq_ignore_ascii_case(clean)) {
            out.push(clean.to_owned());
        }
    }
    out
}

fn build_room_view(room: MeetingRoom, location_name: Option<String>) -> MeetingRoomView {
    let facilities = parse_facilities(&room.facilities_json);
    MeetingRoomView {
        id: room.id,
        agency_id: room.agency_id,
        location_id: room.location_id,
        location_name,
        name: room.name,
        code: room.code,
        floor_label: room.floor_label,
        capacity: room.capacity,
        facilities,
        is_vip_only: room.is_vip_only,
        is_active: room.is_active,
        created_at: room.created_at,
        updated_at: room.updated_at,
    }
}

#[derive(Serialize)]
pub struct MeetingRoomListResponse {
    pub data: Vec<MeetingRoomView>,
}

#[derive(Serialize)]
pub struct MeetingRoomResponse {
    pub data: MeetingRoomView,
}

#[derive(Serialize)]
pub struct RoomBookedSlotView {
    pub visit_id: Uuid,
    pub visit_code: String,
    pub status: VisitStatus,
    pub is_vip: bool,
    pub purpose_category: String,
    pub scheduled_start_at: Option<Timestamp>,
    pub scheduled_end_at: Option<Timestamp>,
}

#[derive(Serialize)]
pub struct RoomAvailabilityItem {
    pub room: MeetingRoomView,
    pub booked_slots: Vec<RoomBookedSlotView>,
}

#[derive(Serialize)]
pub struct RoomAvailabilityResponse {
    pub date: String,
    pub timezone: String,
    pub data: Vec<RoomAvailabilityItem>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filters): Query<MeetingRoomFilters>,
    request: Request,
) -> laravel::Result<Json<MeetingRoomListResponse>> {
    user.authorize(MeetingRoomPolicy::view_any, ()).await?;
    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;

    let locations = Location::query().filter(Location::agency_id.eq(scoped.0)).get().await?;
    let loc_names: std::collections::HashMap<Uuid, String> = locations.into_iter().map(|l| (l.id, l.name)).collect();

    let rooms = MeetingRoom::query()
        .filter(MeetingRoom::agency_id.eq(scoped.0))
        .when_some(filters.location_id, |q, loc_id| {
            q.filter(MeetingRoom::location_id.eq(loc_id))
        })
        .when(filters.active_only.unwrap_or(false), |q| {
            q.filter(MeetingRoom::is_active.eq(true))
        })
        .order_by(MeetingRoom::name.asc())
        .get()
        .await?;

    let data = rooms
        .into_iter()
        .map(|room| {
            let loc_name = loc_names.get(&room.location_id).cloned();
            build_room_view(room, loc_name)
        })
        .collect();

    Ok(Json(MeetingRoomListResponse { data }))
}

pub async fn availability(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<RoomAvailabilityQuery>,
    request: Request,
) -> laravel::Result<Json<RoomAvailabilityResponse>> {
    user.authorize(MeetingRoomPolicy::view_any, ()).await?;
    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;
    let agency = Agency::find(scoped.0).await?.or_abort(404)?;
    let timezone = resolve_timezone(&agency.operating_hours_json);

    let target_date = query.date.unwrap_or_else(|| {
        let now = laravel::now();
        now.in_tz(&timezone)
            .unwrap_or_else(|_| now.in_tz("UTC").expect("UTC valid"))
            .date()
    });

    let start_zoned = target_date
        .at(0, 0, 0, 0)
        .in_tz(&timezone)
        .map_err(|_| InvalidInput::new().with("date", "Tanggal tidak valid."))?;
    let start_ts = start_zoned.timestamp();
    let end_ts = start_zoned.plus(1.day()).timestamp();

    let locations = Location::query().filter(Location::agency_id.eq(scoped.0)).get().await?;
    let loc_names: std::collections::HashMap<Uuid, String> = locations.into_iter().map(|l| (l.id, l.name)).collect();

    let rooms = MeetingRoom::query()
        .filter(MeetingRoom::agency_id.eq(scoped.0) & MeetingRoom::is_active.eq(true))
        .when_some(query.location_id, |q, loc_id| {
            q.filter(MeetingRoom::location_id.eq(loc_id))
        })
        .order_by(MeetingRoom::name.asc())
        .get()
        .await?;

    let visits = Visit::query()
        .filter(Visit::agency_id.eq(scoped.0))
        .filter(Visit::meeting_room_id.is_not_null())
        .filter(Visit::status.is_in([
            VisitStatus::Submitted,
            VisitStatus::Approved,
            VisitStatus::Rescheduled,
            VisitStatus::CheckedIn,
        ]))
        .filter(Visit::scheduled_start_at.is_not_null() & Visit::scheduled_end_at.is_not_null())
        .filter(Visit::scheduled_start_at.lt(end_ts) & Visit::scheduled_end_at.gt(start_ts))
        .order_by(Visit::scheduled_start_at.asc())
        .get()
        .await?;

    let mut slots_by_room: std::collections::HashMap<Uuid, Vec<RoomBookedSlotView>> = std::collections::HashMap::new();
    for v in visits {
        if let Some(room_id) = v.meeting_room_id {
            slots_by_room.entry(room_id).or_default().push(RoomBookedSlotView {
                visit_id: v.id,
                visit_code: v.visit_code,
                status: v.status,
                is_vip: v.is_vip,
                purpose_category: v.purpose_category,
                scheduled_start_at: v.scheduled_start_at,
                scheduled_end_at: v.scheduled_end_at,
            });
        }
    }

    let data = rooms
        .into_iter()
        .map(|room| {
            let loc_name = loc_names.get(&room.location_id).cloned();
            let booked_slots = slots_by_room.remove(&room.id).unwrap_or_default();
            RoomAvailabilityItem {
                room: build_room_view(room, loc_name),
                booked_slots,
            }
        })
        .collect();

    Ok(Json(RoomAvailabilityResponse {
        date: target_date.to_string(),
        timezone,
        data,
    }))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<StoreMeetingRoomInput>,
) -> laravel::Result<laravel::http::Created<MeetingRoomResponse>> {
    user.authorize(MeetingRoomPolicy::create, ()).await?;
    let scoped_id = input.request().extension::<ScopedAgency>().or_abort(403)?.0;
    let (form, req) = input.into_parts();

    let location = ensure_location_in_agency(scoped_id, form.location_id).await?;
    let clean_name = form.name.trim().to_owned();
    let clean_code = form.code.trim().to_uppercase();

    if MeetingRoom::query()
        .filter(MeetingRoom::agency_id.eq(scoped_id) & MeetingRoom::code.eq(&clean_code))
        .exists()
        .await?
    {
        return Err(InvalidInput::new()
            .with("code", "Kode Ruang Rapat sudah digunakan pada OPD ini.")
            .into());
    }

    let floor_label = form
        .floor_label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let capacity = form.capacity.unwrap_or(10);
    let facilities = normalize_facilities(form.facilities);
    let is_vip_only = form.is_vip_only.unwrap_or(false);
    let is_active = form.is_active.unwrap_or(true);

    let room = db::transaction(async |_| {
        let room = create!(MeetingRoom {
            agency_id: scoped_id,
            location_id: location.id,
            name: clean_name.clone(),
            code: clean_code.clone(),
            floor_label,
            capacity,
            facilities_json: json!(facilities),
            is_vip_only,
            is_active,
        })
        .await?;

        record_audit_log(AuditEntry::from_request(
            Some(&req),
            Some(scoped_id),
            Some(user.id),
            "meeting_room.created",
            "meeting_room",
            Some(room.id),
            json!({
                "name": room.name,
                "code": room.code,
                "location_id": room.location_id,
                "is_vip_only": room.is_vip_only,
            }),
        ))
        .await?;

        Ok::<_, laravel::Error>(room)
    })
    .await?;

    Ok(laravel::http::Created(MeetingRoomResponse {
        data: build_room_view(room, Some(location.name)),
    }))
}

pub async fn update_room(
    Authenticated(user): Authenticated<User>,
    Params(room_id): Params<Uuid>,
    input: ValidRequest<UpdateMeetingRoomInput>,
) -> laravel::Result<Json<MeetingRoomResponse>> {
    let scoped_id = input.request().extension::<ScopedAgency>().or_abort(403)?.0;
    let mut room = MeetingRoom::find(room_id).await?.or_abort(404)?;
    user.authorize(MeetingRoomPolicy::update, &room).await?;
    laravel::abort_if(room.agency_id != scoped_id, 404)?;

    let (form, req) = input.into_parts();

    let next_location_id = match form.location_id {
        Sometimes::Present(loc_id) => {
            ensure_location_in_agency(scoped_id, loc_id).await?;
            loc_id
        }
        Sometimes::Missing => room.location_id,
    };

    let next_code = match form.code {
        Sometimes::Present(raw) => raw.trim().to_uppercase(),
        Sometimes::Missing => room.code.clone(),
    };

    if next_code != room.code
        && MeetingRoom::query()
            .filter(
                MeetingRoom::agency_id.eq(scoped_id) & MeetingRoom::code.eq(&next_code) & MeetingRoom::id.ne(room.id),
            )
            .exists()
            .await?
    {
        return Err(InvalidInput::new()
            .with("code", "Kode Ruang Rapat sudah digunakan pada OPD ini.")
            .into());
    }

    let next_name = match form.name {
        Sometimes::Present(raw) => raw.trim().to_owned(),
        Sometimes::Missing => room.name.clone(),
    };

    let next_floor = match form.floor_label {
        Sometimes::Present(opt) => opt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        Sometimes::Missing => room.floor_label.clone(),
    };

    let next_capacity = match form.capacity {
        Sometimes::Present(cap) => cap,
        Sometimes::Missing => room.capacity,
    };

    let next_facilities_json = match form.facilities {
        Sometimes::Present(list) => json!(normalize_facilities(list)),
        Sometimes::Missing => room.facilities_json.clone(),
    };

    let next_vip_only = match form.is_vip_only {
        Sometimes::Present(v) => v,
        Sometimes::Missing => room.is_vip_only,
    };

    let next_active = match form.is_active {
        Sometimes::Present(v) => v,
        Sometimes::Missing => room.is_active,
    };

    db::transaction(async |_| {
        update!(room {
            location_id: next_location_id,
            name: next_name,
            code: next_code,
            floor_label: next_floor,
            capacity: next_capacity,
            facilities_json: next_facilities_json,
            is_vip_only: next_vip_only,
            is_active: next_active,
        })
        .await?;

        record_audit_log(AuditEntry::from_request(
            Some(&req),
            Some(scoped_id),
            Some(user.id),
            "meeting_room.updated",
            "meeting_room",
            Some(room.id),
            json!({
                "name": room.name,
                "code": room.code,
                "is_vip_only": room.is_vip_only,
                "is_active": room.is_active,
            }),
        ))
        .await?;

        Ok::<_, laravel::Error>(())
    })
    .await?;

    let loc_name = Location::find(room.location_id).await?.map(|l| l.name);
    Ok(Json(MeetingRoomResponse {
        data: build_room_view(room, loc_name),
    }))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(room_id): Params<Uuid>,
    request: Request,
) -> laravel::Result<Json<serde_json::Value>> {
    let scoped_id = request.extension::<ScopedAgency>().or_abort(403)?.0;
    let mut room = MeetingRoom::find(room_id).await?.or_abort(404)?;
    user.authorize(MeetingRoomPolicy::delete, &room).await?;
    laravel::abort_if(room.agency_id != scoped_id, 404)?;

    let has_visits = Visit::query()
        .filter(Visit::agency_id.eq(scoped_id) & Visit::meeting_room_id.eq(Some(room.id)))
        .exists()
        .await?;

    let room_id_val = room.id;
    let room_name = room.name.clone();

    db::transaction(async |_| {
        if has_visits {
            update!(room { is_active: false }).await?;
        } else {
            room.delete().await?;
        }

        record_audit_log(AuditEntry::from_request(
            Some(&request),
            Some(scoped_id),
            Some(user.id),
            if has_visits {
                "meeting_room.deactivated"
            } else {
                "meeting_room.deleted"
            },
            "meeting_room",
            Some(room_id_val),
            json!({ "name": room_name }),
        ))
        .await?;

        Ok::<_, laravel::Error>(())
    })
    .await?;

    Ok(Json(json!({
        "message": if has_visits {
            "Ruang Rapat dinonaktifkan karena sudah memiliki riwayat kunjungan."
        } else {
            "Ruang Rapat berhasil dihapus."
        },
        "deactivated": has_visits,
    })))
}
