use laravel::db;
use laravel::http::UploadedFile;
use laravel::model::{create, update};
use laravel::str::Uuid;
use laravel::time::Dates;
use laravel::validation::InvalidInput;
use serde::Deserialize;
use serde_json::json;

use crate::actions::notifications::{dispatch_email_jobs, notify_walk_in_arrived};
use crate::domain::visit_state::{self, VisitTransition};
use crate::models::{
    Agency, Department, IdDocType, Location, MeetingRoom, PartyType, User, UserRole, Visit, VisitEvent, VisitKind,
    VisitMember, VisitStatus,
};
use crate::services::pii::{self, PiiCipher};
use crate::services::storage::{AttachmentKind, store_visit_attachment, validate_uploaded_file};

pub const CURRENT_PRIVACY_POLICY_VERSION: &str = "2026-v1";
pub const MAX_VISIT_MEMBERS: usize = 200;

#[laravel::input]
#[derive(Clone, Debug)]
pub struct VisitMemberInput {
    #[validate(required, max_length(150))]
    pub full_name: String,
    #[validate(max_length(150))]
    pub title_or_role: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct VisitMemberDraft {
    pub full_name: String,
    pub title_or_role: Option<String>,
}

pub struct EncryptedPiiFields {
    pub visitor_phone_enc: Option<Vec<u8>>,
    pub visitor_phone_masked: Option<String>,
    pub id_doc_number_enc: Option<Vec<u8>>,
    pub id_doc_number_masked: Option<String>,
}

pub struct CreateWalkInParams<'a> {
    pub agency: &'a Agency,
    pub department_id: Uuid,
    pub location_id: Option<Uuid>,
    pub host_user_id: Option<Uuid>,
    pub party_type: PartyType,
    pub visitor_name: String,
    pub visitor_origin: Option<String>,
    pub visitor_phone: Option<String>,
    pub visitor_email: Option<String>,
    pub id_doc_type: Option<IdDocType>,
    pub id_doc_number: Option<String>,
    pub planned_guest_count: Option<i32>,
    pub actual_guest_count: Option<i32>,
    pub purpose_category: String,
    pub purpose_detail: Option<String>,
    pub visitor_badge_number: Option<String>,
    pub members: Vec<VisitMemberDraft>,
    pub photo: Option<&'a UploadedFile>,
    pub actor_user_id: Option<Uuid>,
    pub require_badge: bool,
    pub source: &'a str,
}

pub fn parse_members_input(
    members: Vec<VisitMemberInput>,
    members_json: Option<&str>,
) -> Result<Vec<VisitMemberDraft>, InvalidInput> {
    let mut drafts = Vec::new();

    for (idx, item) in members.into_iter().enumerate() {
        let name = item.full_name.trim().to_owned();
        if name.is_empty() {
            return Err(InvalidInput::new().with(format!("members.{idx}.full_name"), "Nama anggota wajib diisi."));
        }
        if name.chars().count() > 150 {
            return Err(InvalidInput::new().with(
                format!("members.{idx}.full_name"),
                "Nama anggota maksimal 150 karakter.",
            ));
        }
        let title = item
            .title_or_role
            .map(|val| val.trim().to_owned())
            .filter(|val| !val.is_empty());
        if let Some(ref role_text) = title
            && role_text.chars().count() > 150
        {
            return Err(InvalidInput::new().with(
                format!("members.{idx}.title_or_role"),
                "Jabatan/peran anggota maksimal 150 karakter.",
            ));
        }
        drafts.push(VisitMemberDraft {
            full_name: name,
            title_or_role: title,
        });
    }

    if let Some(raw_json) = members_json.map(str::trim).filter(|val| !val.is_empty()) {
        let parsed: Vec<VisitMemberDraft> = serde_json::from_str(raw_json)
            .map_err(|_| InvalidInput::new().with("members_json", "Format JSON daftar anggota tidak valid."))?;
        for (idx, item) in parsed.into_iter().enumerate() {
            let name = item.full_name.trim().to_owned();
            if name.is_empty() {
                return Err(
                    InvalidInput::new().with("members_json", format!("Nama anggota ke-{} wajib diisi.", idx + 1))
                );
            }
            if name.chars().count() > 150 {
                return Err(InvalidInput::new().with(
                    "members_json",
                    format!("Nama anggota ke-{} maksimal 150 karakter.", idx + 1),
                ));
            }
            let title = item
                .title_or_role
                .map(|val| val.trim().to_owned())
                .filter(|val| !val.is_empty());
            if let Some(ref role_text) = title
                && role_text.chars().count() > 150
            {
                return Err(InvalidInput::new().with(
                    "members_json",
                    format!("Jabatan/peran anggota ke-{} maksimal 150 karakter.", idx + 1),
                ));
            }
            drafts.push(VisitMemberDraft {
                full_name: name,
                title_or_role: title,
            });
        }
    }

    if drafts.len() > MAX_VISIT_MEMBERS {
        return Err(InvalidInput::new().with(
            "members",
            format!("Jumlah daftar anggota maksimal {MAX_VISIT_MEMBERS} orang."),
        ));
    }

    Ok(drafts)
}

pub fn validate_id_doc_pair(id_doc_type: Option<IdDocType>, id_doc_number: Option<&str>, errors: &mut InvalidInput) {
    let number_present = id_doc_number.map(str::trim).is_some_and(|val| !val.is_empty());
    match (id_doc_type, number_present) {
        (Some(_), false) => {
            errors.add(
                "id_doc_number",
                "Nomor identitas wajib diisi jika jenis identitas dipilih.",
            );
        }
        (None, true) => {
            errors.add(
                "id_doc_type",
                "Jenis identitas wajib dipilih jika nomor identitas diisi.",
            );
        }
        _ => {}
    }
}

pub fn encrypt_and_mask_pii(phone: Option<&str>, id_doc_number: Option<&str>) -> laravel::Result<EncryptedPiiFields> {
    let cipher = PiiCipher::from_config()?;

    let clean_phone = phone.map(str::trim).filter(|val| !val.is_empty());
    let clean_id = id_doc_number.map(str::trim).filter(|val| !val.is_empty());

    let visitor_phone_enc = cipher.encrypt_optional(clean_phone)?;
    let visitor_phone_masked = clean_phone.map(pii::mask_phone);
    let id_doc_number_enc = cipher.encrypt_optional(clean_id)?;
    let id_doc_number_masked = clean_id.map(pii::mask_id_doc_number);

    Ok(EncryptedPiiFields {
        visitor_phone_enc,
        visitor_phone_masked,
        id_doc_number_enc,
        id_doc_number_masked,
    })
}

pub async fn generate_unique_visit_code() -> laravel::Result<String> {
    let date_part = laravel::now()
        .in_tz("Asia/Jakarta")
        .unwrap_or_else(|_| laravel::now())
        .format("%Y%m%d");

    for _ in 0..8 {
        let mut bytes = [0u8; 3];
        getrandom::fill(&mut bytes)?;
        let suffix = hex::encode_upper(bytes);
        let candidate = format!("VST-{date_part}-{suffix}");
        let exists = Visit::query().filter(Visit::visit_code.eq(&candidate)).exists().await?;
        if !exists {
            return Ok(candidate);
        }
    }

    laravel::abort!(500, "Gagal menghasilkan Kode Kunjungan unik.")
}

pub async fn ensure_department_in_agency(agency_id: Uuid, department_id: Uuid) -> laravel::Result<Department> {
    let Some(dept) = Department::query()
        .filter(Department::id.eq(department_id) & Department::agency_id.eq(agency_id) & Department::is_active.eq(true))
        .first()
        .await?
    else {
        return Err(InvalidInput::new()
            .with(
                "department_id",
                "Unit Kerja tidak ditemukan atau tidak aktif pada OPD ini.",
            )
            .into());
    };

    Ok(dept)
}

pub async fn ensure_location_in_agency(agency_id: Uuid, location_id: Uuid) -> laravel::Result<Location> {
    let Some(loc) = Location::query()
        .filter(Location::id.eq(location_id) & Location::agency_id.eq(agency_id) & Location::is_active.eq(true))
        .first()
        .await?
    else {
        return Err(InvalidInput::new()
            .with("location_id", "Lokasi tidak ditemukan atau tidak aktif pada OPD ini.")
            .into());
    };

    Ok(loc)
}

pub async fn ensure_host_in_agency(agency_id: Uuid, host_user_id: Uuid) -> laravel::Result<User> {
    let Some(host) = User::query()
        .filter(
            User::id.eq(host_user_id)
                & User::agency_id.eq(Some(agency_id))
                & User::is_active.eq(true)
                & User::role.is_in([UserRole::ApproverHost, UserRole::AgencyAdmin]),
        )
        .first()
        .await?
    else {
        return Err(InvalidInput::new()
            .with(
                "host_user_id",
                "Tuan Rumah tidak ditemukan atau tidak aktif pada OPD ini.",
            )
            .into());
    };

    Ok(host)
}

pub async fn ensure_meeting_room_in_agency(
    agency_id: Uuid,
    meeting_room_id: Uuid,
    allow_vip_only: bool,
) -> laravel::Result<MeetingRoom> {
    let Some(room) = MeetingRoom::query()
        .filter(
            MeetingRoom::id.eq(meeting_room_id)
                & MeetingRoom::agency_id.eq(agency_id)
                & MeetingRoom::is_active.eq(true),
        )
        .first()
        .await?
    else {
        return Err(InvalidInput::new()
            .with(
                "meeting_room_id",
                "Ruang Rapat tidak ditemukan atau tidak aktif pada OPD ini.",
            )
            .into());
    };

    if !allow_vip_only && room.is_vip_only {
        return Err(InvalidInput::new()
            .with(
                "meeting_room_id",
                "Ruang Rapat ini khusus protokol VIP dan ditetapkan oleh TU / Admin OPD.",
            )
            .into());
    }

    Ok(room)
}

pub async fn ensure_protocol_officer_in_agency(agency_id: Uuid, user_id: Uuid) -> laravel::Result<User> {
    let Some(officer) = User::query()
        .filter(User::id.eq(user_id) & User::agency_id.eq(Some(agency_id)) & User::is_active.eq(true))
        .first()
        .await?
    else {
        return Err(InvalidInput::new()
            .with(
                "protocol_officer_user_id",
                "Petugas Protokol tidak ditemukan atau tidak aktif pada OPD ini.",
            )
            .into());
    };

    Ok(officer)
}

pub async fn record_visit_event(
    visit_id: Uuid,
    agency_id: Uuid,
    event_type: &str,
    actor_user_id: Option<Uuid>,
    note: Option<String>,
    metadata_json: serde_json::Value,
) -> laravel::Result<VisitEvent> {
    create!(VisitEvent {
        visit_id,
        agency_id,
        event_type: event_type.to_owned(),
        actor_user_id,
        note,
        metadata_json,
    })
    .await
}

pub async fn create_walk_in_visit(
    params: CreateWalkInParams<'_>,
) -> laravel::Result<(Visit, Vec<VisitMember>, VisitEvent)> {
    if let Some(photo_file) = params.photo {
        validate_uploaded_file(photo_file, AttachmentKind::VisitPhoto, "photo")?;
    }

    let mut errors = InvalidInput::new();
    validate_id_doc_pair(params.id_doc_type, params.id_doc_number.as_deref(), &mut errors);

    let clean_badge = params
        .visitor_badge_number
        .map(|val| val.trim().to_owned())
        .filter(|val| !val.is_empty());

    if params.require_badge && params.agency.use_visitor_badge && clean_badge.is_none() {
        errors.add(
            "visitor_badge_number",
            "Nomor Kartu Tamu wajib diisi sesuai kebijakan OPD ini.",
        );
    }

    let resolved_guest_count = match params.party_type {
        PartyType::Individual => {
            let count = params.actual_guest_count.or(params.planned_guest_count).unwrap_or(1);
            if count != 1 {
                errors.add("actual_guest_count", "Kunjungan individu harus berjumlah tepat 1 tamu.");
            }
            1
        }
        PartyType::Group => {
            let fallback = i32::try_from(params.members.len()).unwrap_or(2).max(2);
            let count = params
                .actual_guest_count
                .or(params.planned_guest_count)
                .unwrap_or(fallback);
            if count < 2 {
                errors.add("actual_guest_count", "Kunjungan rombongan minimal berjumlah 2 tamu.");
            }
            count
        }
    };

    if !errors.is_empty() {
        return Err(errors.into());
    }

    ensure_department_in_agency(params.agency.id, params.department_id).await?;
    if let Some(loc_id) = params.location_id {
        ensure_location_in_agency(params.agency.id, loc_id).await?;
    }
    if let Some(host_id) = params.host_user_id {
        ensure_host_in_agency(params.agency.id, host_id).await?;
    }

    let pii_fields = encrypt_and_mask_pii(params.visitor_phone.as_deref(), params.id_doc_number.as_deref())?;
    let visit_code = generate_unique_visit_code().await?;
    let now = laravel::now().timestamp();

    let agency_id = params.agency.id;
    let department_id = params.department_id;
    let location_id = params.location_id;
    let host_user_id = params.host_user_id;
    let party_type = params.party_type;
    let visitor_name = params.visitor_name.trim().to_owned();
    let visitor_origin = params
        .visitor_origin
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty());
    let visitor_email = params
        .visitor_email
        .map(|v| v.trim().to_lowercase())
        .filter(|v| !v.is_empty());
    let id_doc_type = params.id_doc_type;
    let purpose_category = params.purpose_category.trim().to_owned();
    let purpose_detail = params
        .purpose_detail
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty());
    let members_draft = params.members;
    let actor_user_id = params.actor_user_id;
    let source = params.source;

    let (mut visit, created_members, event, email_jobs) = db::transaction(async |_| {
        let visit = create!(Visit {
            agency_id,
            department_id,
            location_id,
            meeting_room_id: None::<Uuid>,
            host_user_id,
            visit_code: visit_code.clone(),
            tracking_token_hash: None::<String>,
            visit_kind: VisitKind::WalkIn,
            party_type,
            status: VisitStatus::CheckedIn,
            is_vip: false,
            vip_tier: None::<crate::models::VipTier>,
            protocol_officer_user_id: None::<Uuid>,
            protocol_notes: None::<String>,
            parking_slot: None::<String>,
            vip_priority_notified_at: None::<laravel::time::Timestamp>,
            visitor_name,
            visitor_origin,
            visitor_phone_enc: pii_fields.visitor_phone_enc,
            visitor_phone_masked: pii_fields.visitor_phone_masked,
            visitor_email,
            id_doc_type,
            id_doc_number_enc: pii_fields.id_doc_number_enc,
            id_doc_number_masked: pii_fields.id_doc_number_masked,
            photo_object_key: None::<String>,
            planned_guest_count: resolved_guest_count,
            actual_guest_count: Some(resolved_guest_count),
            purpose_category,
            purpose_detail,
            letter_object_key: None::<String>,
            scheduled_start_at: Some(now),
            scheduled_end_at: None::<laravel::time::Timestamp>,
            visitor_badge_number: clean_badge.clone(),
            checked_in_at: Some(now),
            checked_in_by: actor_user_id,
            checked_out_at: None::<laravel::time::Timestamp>,
            checked_out_by: None::<Uuid>,
            privacy_consent_at: now,
            privacy_policy_version: CURRENT_PRIVACY_POLICY_VERSION.to_owned(),
            anonymized_at: None::<laravel::time::Timestamp>,
        })
        .await?;

        let mut created_members = Vec::with_capacity(members_draft.len());
        for member in members_draft {
            let saved = create!(VisitMember {
                visit_id: visit.id,
                agency_id,
                full_name: member.full_name,
                title_or_role: member.title_or_role,
                checked_in: true,
                anonymized_at: None::<laravel::time::Timestamp>,
            })
            .await?;
            created_members.push(saved);
        }

        let event = record_visit_event(
            visit.id,
            agency_id,
            "visit.walk_in_checked_in",
            actor_user_id,
            None,
            json!({
                "source": source,
                "actual_guest_count": resolved_guest_count,
                "visitor_badge_number": clean_badge,
                "location_id": location_id,
            }),
        )
        .await?;

        let email_jobs = notify_walk_in_arrived(&visit, params.agency).await?;

        Ok::<_, laravel::Error>((visit, created_members, event, email_jobs))
    })
    .await?;

    dispatch_email_jobs(email_jobs).await?;

    if let Some(photo_file) = params.photo {
        let photo_key = store_visit_attachment(
            visit.agency_id,
            visit.id,
            AttachmentKind::VisitPhoto,
            photo_file,
            "photo",
        )
        .await?;
        update!(visit {
            photo_object_key: Some(photo_key)
        })
        .await?;
    }

    Ok((visit, created_members, event))
}

#[allow(clippy::too_many_arguments)]
pub async fn check_in_visit(
    mut visit: Visit,
    agency: &Agency,
    actor_user_id: Option<Uuid>,
    actual_guest_count: Option<i32>,
    visitor_badge_number: Option<String>,
    location_id: Option<Uuid>,
    checked_in_member_ids: Vec<Uuid>,
    note: Option<String>,
    require_badge: bool,
    source: &str,
) -> laravel::Result<(Visit, VisitEvent)> {
    let next_status = match visit_state::transition(visit.status, VisitTransition::CheckIn) {
        Ok(status) => status,
        Err(err) => laravel::abort!(409, "{err}"),
    };

    let clean_badge = visitor_badge_number
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty());

    if require_badge && agency.use_visitor_badge && clean_badge.is_none() {
        return Err(InvalidInput::new()
            .with(
                "visitor_badge_number",
                "Nomor Kartu Tamu wajib diisi saat check-in pada OPD ini.",
            )
            .into());
    }

    let resolved_location_id = if let Some(loc_id) = location_id {
        ensure_location_in_agency(agency.id, loc_id).await?;
        Some(loc_id)
    } else {
        visit.location_id
    };

    let resolved_count = match visit.party_type {
        PartyType::Individual => {
            let count = actual_guest_count.unwrap_or(1);
            if count != 1 {
                return Err(InvalidInput::new()
                    .with(
                        "actual_guest_count",
                        "Jumlah hadir aktual untuk kunjungan individu harus 1.",
                    )
                    .into());
            }
            1
        }
        PartyType::Group => {
            let count = actual_guest_count.unwrap_or(visit.planned_guest_count.max(1));
            if count < 1 {
                return Err(InvalidInput::new()
                    .with("actual_guest_count", "Jumlah hadir aktual minimal 1 orang.")
                    .into());
            }
            count
        }
    };

    let now = laravel::now().timestamp();
    let clean_note = note.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());

    let event = db::transaction(async |_| {
        update!(visit {
            status: next_status,
            actual_guest_count: Some(resolved_count),
            visitor_badge_number: clean_badge.clone(),
            location_id: resolved_location_id,
            checked_in_at: Some(now),
            checked_in_by: actor_user_id,
        })
        .await?;

        if !checked_in_member_ids.is_empty() {
            let mut members = VisitMember::query()
                .filter(
                    VisitMember::visit_id.eq(visit.id)
                        & VisitMember::agency_id.eq(visit.agency_id)
                        & VisitMember::id.is_in(&checked_in_member_ids),
                )
                .get()
                .await?;
            for member in &mut members {
                update!(member { checked_in: true }).await?;
            }
        }

        record_visit_event(
            visit.id,
            visit.agency_id,
            "visit.checked_in",
            actor_user_id,
            clean_note,
            json!({
                "source": source,
                "actual_guest_count": resolved_count,
                "visitor_badge_number": clean_badge,
                "location_id": resolved_location_id,
            }),
        )
        .await
    })
    .await?;

    Ok((visit, event))
}

pub async fn check_out_visit(
    mut visit: Visit,
    actor_user_id: Option<Uuid>,
    note: Option<String>,
    source: &str,
) -> laravel::Result<(Visit, VisitEvent)> {
    let next_status = match visit_state::transition(visit.status, VisitTransition::CheckOut) {
        Ok(status) => status,
        Err(err) => laravel::abort!(409, "{err}"),
    };

    let now = laravel::now().timestamp();
    let clean_note = note.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());

    let event = db::transaction(async |_| {
        update!(visit {
            status: next_status,
            checked_out_at: Some(now),
            checked_out_by: actor_user_id,
        })
        .await?;

        record_visit_event(
            visit.id,
            visit.agency_id,
            "visit.checked_out",
            actor_user_id,
            clean_note,
            json!({ "source": source }),
        )
        .await
    })
    .await?;

    Ok((visit, event))
}
