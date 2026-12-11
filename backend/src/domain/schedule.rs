use laravel::str::Uuid;
use laravel::time::{Dates, Timestamp, ToSpan, Weekday, civil};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::models::{Agency, MeetingRoom, Visit, VisitStatus};

const DEFAULT_TIMEZONE: &str = "Asia/Jakarta";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleWarning {
    pub code: String,
    pub message: String,
    pub metadata: serde_json::Value,
}

fn weekday_key(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "mon",
        Weekday::Tuesday => "tue",
        Weekday::Wednesday => "wed",
        Weekday::Thursday => "thu",
        Weekday::Friday => "fri",
        Weekday::Saturday => "sat",
        Weekday::Sunday => "sun",
    }
}

fn parse_hhmm(raw: &str) -> Option<civil::Time> {
    let (h_str, m_str) = raw.trim().split_once(':')?;
    let hour: i8 = h_str.parse().ok()?;
    let minute: i8 = m_str.parse().ok()?;
    civil::Time::new(hour, minute, 0, 0).ok()
}

pub fn resolve_timezone(operating_hours_json: &serde_json::Value) -> String {
    let requested = operating_hours_json
        .get("timezone")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(tz) = requested
        && Timestamp::UNIX_EPOCH.in_tz(tz).is_ok()
    {
        return tz.to_owned();
    }

    DEFAULT_TIMEZONE.to_owned()
}

fn closing_time_for_date(operating_hours_json: &serde_json::Value, date: civil::Date) -> civil::Time {
    let default_close = civil::Time::new(17, 0, 0, 0).expect("valid default closing time");
    let Some(days) = operating_hours_json.get("days").and_then(|v| v.as_object()) else {
        return default_close;
    };
    let day_key = weekday_key(date.weekday());
    days.get(day_key)
        .and_then(|v| v.get("close"))
        .and_then(|v| v.as_str())
        .and_then(parse_hhmm)
        .unwrap_or(default_close)
}

pub fn eod_auto_close_cutoff(operating_hours_json: &serde_json::Value, checked_in_at: Timestamp) -> Timestamp {
    let tz = resolve_timezone(operating_hours_json);
    let checked_local = checked_in_at
        .in_tz(&tz)
        .unwrap_or_else(|_| checked_in_at.in_tz("UTC").expect("UTC valid"));

    let close_time = closing_time_for_date(operating_hours_json, checked_local.date());
    if let Ok(same_day_close) = checked_local
        .date()
        .at(close_time.hour(), close_time.minute(), close_time.second(), 0)
        .in_tz(&tz)
    {
        let same_day_cutoff = same_day_close.plus(60.minutes()).timestamp();
        if checked_in_at <= same_day_cutoff {
            return same_day_cutoff;
        }
    }

    if let Ok(next_date) = checked_local.date().tomorrow() {
        let next_close = closing_time_for_date(operating_hours_json, next_date);
        if let Ok(next_zoned) = next_date
            .at(next_close.hour(), next_close.minute(), next_close.second(), 0)
            .in_tz(&tz)
        {
            return next_zoned.plus(60.minutes()).timestamp();
        }
    }

    checked_in_at.plus(24.hours())
}

pub fn is_visit_date_expired(
    operating_hours_json: &serde_json::Value,
    scheduled_end_at: Option<Timestamp>,
    scheduled_start_at: Option<Timestamp>,
    created_at: Timestamp,
    now: Timestamp,
) -> bool {
    let tz = resolve_timezone(operating_hours_json);
    let ref_ts = scheduled_end_at.or(scheduled_start_at).unwrap_or(created_at);

    let ref_local = ref_ts
        .in_tz(&tz)
        .unwrap_or_else(|_| ref_ts.in_tz("UTC").expect("UTC valid"));
    let now_local = now.in_tz(&tz).unwrap_or_else(|_| now.in_tz("UTC").expect("UTC valid"));

    ref_local.date() < now_local.date()
}

pub fn check_operating_hours(
    operating_hours_json: &serde_json::Value,
    start: Timestamp,
    end: Timestamp,
) -> Vec<ScheduleWarning> {
    let Some(days) = operating_hours_json.get("days").and_then(|v| v.as_object()) else {
        return Vec::new();
    };
    if days.is_empty() {
        return Vec::new();
    }

    let requested_tz = operating_hours_json
        .get("timezone")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_TIMEZONE);

    let (timezone, start_zoned, end_zoned) = match (start.in_tz(requested_tz), end.in_tz(requested_tz)) {
        (Ok(s), Ok(e)) => (requested_tz, s, e),
        _ => match (start.in_tz(DEFAULT_TIMEZONE), end.in_tz(DEFAULT_TIMEZONE)) {
            (Ok(s), Ok(e)) => (DEFAULT_TIMEZONE, s, e),
            _ => return Vec::new(),
        },
    };

    if start_zoned.date() != end_zoned.date() {
        return vec![ScheduleWarning {
            code: "outside_operating_hours".to_owned(),
            message: "Waktu kunjungan melintasi hari dan berada di luar jam operasional OPD.".to_owned(),
            metadata: json!({
                "timezone": timezone,
                "reason": "cross_day",
            }),
        }];
    }

    let day_key = weekday_key(start_zoned.weekday());
    let Some(day_window) = days.get(day_key).and_then(|v| v.as_object()) else {
        return vec![ScheduleWarning {
            code: "outside_operating_hours".to_owned(),
            message: "Hari kunjungan berada di luar hari layanan operasional OPD.".to_owned(),
            metadata: json!({
                "day": day_key,
                "timezone": timezone,
                "reason": "closed_day",
            }),
        }];
    };

    let open_str = day_window.get("open").and_then(|v| v.as_str()).unwrap_or("");
    let close_str = day_window.get("close").and_then(|v| v.as_str()).unwrap_or("");

    let (Some(open_time), Some(close_time)) = (parse_hhmm(open_str), parse_hhmm(close_str)) else {
        return Vec::new();
    };

    if start_zoned.time() < open_time || end_zoned.time() > close_time {
        return vec![ScheduleWarning {
            code: "outside_operating_hours".to_owned(),
            message: format!(
                "Jadwal berada di luar jam operasional OPD ({open_str}–{close_str} {timezone}). Pengajuan tetap dapat dikirim untuk ditinjau."
            ),
            metadata: json!({
                "day": day_key,
                "open": open_str,
                "close": close_str,
                "timezone": timezone,
            }),
        }];
    }

    Vec::new()
}

pub async fn find_host_schedule_conflicts(
    agency_id: Uuid,
    host_user_id: Uuid,
    start: Timestamp,
    end: Timestamp,
    exclude_visit_id: Option<Uuid>,
) -> laravel::Result<Vec<ScheduleWarning>> {
    let active_statuses = [
        VisitStatus::Submitted,
        VisitStatus::Approved,
        VisitStatus::Rescheduled,
        VisitStatus::CheckedIn,
    ];

    let conflict_count = Visit::query()
        .filter(Visit::agency_id.eq(agency_id))
        .filter(Visit::host_user_id.eq(Some(host_user_id)))
        .filter(Visit::status.is_in(active_statuses))
        .filter(Visit::scheduled_start_at.is_not_null() & Visit::scheduled_end_at.is_not_null())
        .filter(Visit::scheduled_start_at.lt(end) & Visit::scheduled_end_at.gt(start))
        .when_some(exclude_visit_id, |query, visit_id| query.filter(Visit::id.ne(visit_id)))
        .count()
        .await?;

    if conflict_count == 0 {
        return Ok(Vec::new());
    }

    Ok(vec![ScheduleWarning {
        code: "host_schedule_conflict".to_owned(),
        message: "Tuan Rumah memiliki jadwal kunjungan lain yang beririsan pada rentang waktu ini. Pengajuan tetap dapat dilanjutkan untuk ditinjau."
            .to_owned(),
        metadata: json!({
            "conflict_count": conflict_count,
        }),
    }])
}

pub async fn find_meeting_room_conflicts(
    agency_id: Uuid,
    meeting_room_id: Uuid,
    start: Timestamp,
    end: Timestamp,
    exclude_visit_id: Option<Uuid>,
    blocking_only: bool,
) -> laravel::Result<Vec<Visit>> {
    let statuses = if blocking_only {
        vec![VisitStatus::Approved, VisitStatus::CheckedIn]
    } else {
        vec![
            VisitStatus::Submitted,
            VisitStatus::Approved,
            VisitStatus::Rescheduled,
            VisitStatus::CheckedIn,
        ]
    };

    Visit::query()
        .filter(Visit::agency_id.eq(agency_id))
        .filter(Visit::meeting_room_id.eq(Some(meeting_room_id)))
        .filter(Visit::status.is_in(statuses))
        .filter(Visit::scheduled_start_at.is_not_null() & Visit::scheduled_end_at.is_not_null())
        .filter(Visit::scheduled_start_at.lt(end) & Visit::scheduled_end_at.gt(start))
        .when_some(exclude_visit_id, |query, visit_id| query.filter(Visit::id.ne(visit_id)))
        .order_by(Visit::scheduled_start_at.asc())
        .get()
        .await
}

pub fn check_meeting_room_capacity(room: &MeetingRoom, guest_count: i32) -> Option<ScheduleWarning> {
    if guest_count <= room.capacity {
        return None;
    }
    Some(ScheduleWarning {
        code: "meeting_room_capacity_exceeded".to_owned(),
        message: format!(
            "Jumlah tamu ({guest_count} orang) melebihi kapasitas {} ({} orang). Pengajuan tetap dapat ditinjau.",
            room.name, room.capacity
        ),
        metadata: json!({
            "meeting_room_id": room.id,
            "room_name": room.name,
            "capacity": room.capacity,
            "guest_count": guest_count,
        }),
    })
}

pub async fn evaluate_room_schedule_warnings(
    agency_id: Uuid,
    room: &MeetingRoom,
    guest_count: i32,
    start: Timestamp,
    end: Timestamp,
    exclude_visit_id: Option<Uuid>,
) -> laravel::Result<Vec<ScheduleWarning>> {
    let mut warnings = Vec::new();
    if let Some(cap_warning) = check_meeting_room_capacity(room, guest_count) {
        warnings.push(cap_warning);
    }

    let conflicts = find_meeting_room_conflicts(agency_id, room.id, start, end, exclude_visit_id, false).await?;
    if !conflicts.is_empty() {
        let conflicting_codes: Vec<String> = conflicts.into_iter().map(|v| v.visit_code).collect();
        warnings.push(ScheduleWarning {
            code: "meeting_room_conflict".to_owned(),
            message: format!(
                "{} sudah memiliki agenda lain yang beririsan pada waktu ini ({}).",
                room.name,
                conflicting_codes.join(", ")
            ),
            metadata: json!({
                "meeting_room_id": room.id,
                "room_name": room.name,
                "conflicting_visit_codes": conflicting_codes,
            }),
        });
    }

    Ok(warnings)
}

pub async fn evaluate_schedule_warnings(
    agency: &Agency,
    host_user_id: Option<Uuid>,
    start: Timestamp,
    end: Timestamp,
    exclude_visit_id: Option<Uuid>,
) -> laravel::Result<Vec<ScheduleWarning>> {
    let mut warnings = check_operating_hours(&agency.operating_hours_json, start, end);

    if let Some(host_id) = host_user_id {
        let mut host_warnings = find_host_schedule_conflicts(agency.id, host_id, start, end, exclude_visit_id).await?;
        warnings.append(&mut host_warnings);
    }

    Ok(warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_operating_hours() -> serde_json::Value {
        json!({
            "timezone": "Asia/Jakarta",
            "days": {
                "mon": { "open": "08:00", "close": "16:00" },
                "tue": { "open": "08:00", "close": "16:00" },
                "wed": { "open": "08:00", "close": "16:00" },
                "thu": { "open": "08:00", "close": "16:00" },
                "fri": { "open": "08:00", "close": "16:30" }
            }
        })
    }

    #[test]
    fn inside_operating_hours_produces_no_warnings() {
        let hours = sample_operating_hours();
        // Monday 2026-12-14 09:00-10:30 WIB (+07:00) == 02:00-03:30 UTC
        let start: Timestamp = "2026-12-14T02:00:00Z".parse().unwrap();
        let end: Timestamp = "2026-12-14T03:30:00Z".parse().unwrap();

        let warnings = check_operating_hours(&hours, start, end);
        assert!(warnings.is_empty());
    }

    #[test]
    fn before_opening_and_after_closing_emit_outside_operating_hours() {
        let hours = sample_operating_hours();

        // Monday 07:30-08:30 WIB (+07:00) == 00:30-01:30 UTC
        let early_start: Timestamp = "2026-12-14T00:30:00Z".parse().unwrap();
        let early_end: Timestamp = "2026-12-14T01:30:00Z".parse().unwrap();
        let early_warnings = check_operating_hours(&hours, early_start, early_end);
        assert_eq!(early_warnings.len(), 1);
        assert_eq!(early_warnings[0].code, "outside_operating_hours");
        assert_eq!(early_warnings[0].metadata["day"], "mon");

        // Monday 15:30-16:30 WIB (+07:00) == 08:30-09:30 UTC
        let late_start: Timestamp = "2026-12-14T08:30:00Z".parse().unwrap();
        let late_end: Timestamp = "2026-12-14T09:30:00Z".parse().unwrap();
        let late_warnings = check_operating_hours(&hours, late_start, late_end);
        assert_eq!(late_warnings.len(), 1);
        assert_eq!(late_warnings[0].code, "outside_operating_hours");
    }

    #[test]
    fn closed_day_and_cross_day_emit_warnings() {
        let hours = sample_operating_hours();

        // Saturday 2026-12-12 09:00-10:00 WIB (+07:00)
        let sat_start: Timestamp = "2026-12-12T02:00:00Z".parse().unwrap();
        let sat_end: Timestamp = "2026-12-12T03:00:00Z".parse().unwrap();
        let sat_warnings = check_operating_hours(&hours, sat_start, sat_end);
        assert_eq!(sat_warnings.len(), 1);
        assert_eq!(sat_warnings[0].metadata["reason"], "closed_day");
        assert_eq!(sat_warnings[0].metadata["day"], "sat");

        // Cross-day Monday 15:00 WIB -> Tuesday 09:00 WIB
        let cross_start: Timestamp = "2026-12-14T08:00:00Z".parse().unwrap();
        let cross_end: Timestamp = "2026-12-15T02:00:00Z".parse().unwrap();
        let cross_warnings = check_operating_hours(&hours, cross_start, cross_end);
        assert_eq!(cross_warnings.len(), 1);
        assert_eq!(cross_warnings[0].metadata["reason"], "cross_day");
    }

    #[test]
    fn respects_non_wib_timezone_configuration() {
        let hours = json!({
            "timezone": "Asia/Makassar",
            "days": {
                "mon": { "open": "08:00", "close": "16:00" }
            }
        });
        // Monday 08:30-09:30 WITA (+08:00) == 00:30-01:30 UTC (would be 07:30 WIB, so valid only in WITA)
        let start: Timestamp = "2026-12-14T00:30:00Z".parse().unwrap();
        let end: Timestamp = "2026-12-14T01:30:00Z".parse().unwrap();

        let warnings = check_operating_hours(&hours, start, end);
        assert!(warnings.is_empty());
    }

    #[test]
    fn calculates_eod_auto_close_cutoff_respecting_timezone_and_60_min_grace() {
        let hours = sample_operating_hours();
        // Monday 09:00 WIB == 02:00 UTC, closes 16:00 WIB -> cutoff 17:00 WIB == 10:00 UTC
        let checked_in: Timestamp = "2026-12-14T02:00:00Z".parse().unwrap();
        let expected_cutoff: Timestamp = "2026-12-14T10:00:00Z".parse().unwrap();
        assert_eq!(eod_auto_close_cutoff(&hours, checked_in), expected_cutoff);

        // Friday closes at 16:30 WIB -> cutoff 17:30 WIB == 10:30 UTC
        let fri_checked_in: Timestamp = "2026-12-18T02:00:00Z".parse().unwrap();
        let expected_fri_cutoff: Timestamp = "2026-12-18T10:30:00Z".parse().unwrap();
        assert_eq!(eod_auto_close_cutoff(&hours, fri_checked_in), expected_fri_cutoff);
    }

    #[test]
    fn checks_visit_date_expiration_in_agency_timezone() {
        let hours = sample_operating_hours();
        // Scheduled 2026-12-14 09:00-10:00 WIB (02:00-03:00 UTC)
        let start: Timestamp = "2026-12-14T02:00:00Z".parse().unwrap();
        let end: Timestamp = "2026-12-14T03:00:00Z".parse().unwrap();
        let created: Timestamp = "2026-12-10T02:00:00Z".parse().unwrap();

        // 2026-12-14 23:30 WIB == 2026-12-14 16:30 UTC -> still same calendar date in WIB
        let same_day_late: Timestamp = "2026-12-14T16:30:00Z".parse().unwrap();
        assert!(!is_visit_date_expired(
            &hours,
            Some(end),
            Some(start),
            created,
            same_day_late
        ));

        // 2026-12-15 00:05 WIB == 2026-12-14 17:05 UTC -> expired in WIB!
        let next_day_early: Timestamp = "2026-12-14T17:05:00Z".parse().unwrap();
        assert!(is_visit_date_expired(
            &hours,
            Some(end),
            Some(start),
            created,
            next_day_early
        ));
    }
}
