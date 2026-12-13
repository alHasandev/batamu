use std::collections::BTreeMap;
use std::io::Cursor;

use laravel::db::{self, col};
use laravel::str::Uuid;
use laravel::time::{Dates, Timestamp, civil};
use laravel::validation::InvalidInput;
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str};
use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook};
use serde::{Deserialize, Serialize};

use crate::domain::ikm::{IkmElementBreakdown, aggregate_ikm_from_sums};
use crate::domain::schedule::resolve_timezone;
use crate::models::{Agency, IdDocType, PartyType, User, UserRole, VisitKind, VisitStatus};
use crate::services::storage;

const MAX_EXPORT_ROWS: u64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Csv,
    Xlsx,
    Pdf,
}

impl ExportFormat {
    pub fn parse_query(raw: Option<&str>) -> Result<Self, InvalidInput> {
        let normalized = raw
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("csv")
            .to_ascii_lowercase();

        match normalized.as_str() {
            "csv" => Ok(Self::Csv),
            "xlsx" => Ok(Self::Xlsx),
            "pdf" => Ok(Self::Pdf),
            _ => Err(InvalidInput::new().with("format", "Format ekspor harus 'csv', 'xlsx', atau 'pdf'.")),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Xlsx => "xlsx",
            Self::Pdf => "pdf",
        }
    }

    pub const fn extension(self) -> &'static str {
        self.as_str()
    }

    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Csv => "text/csv; charset=utf-8",
            Self::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Self::Pdf => "application/pdf",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct AgencyReportFilters {
    pub search: Option<String>,
    pub from: Option<civil::Date>,
    pub to: Option<civil::Date>,
    pub department_id: Option<Uuid>,
    pub location_id: Option<Uuid>,
    pub visit_kind: Option<VisitKind>,
    pub status: Option<VisitStatus>,
}

#[derive(Clone, Debug, Default)]
pub struct ParentReportFilters {
    pub from: Option<civil::Date>,
    pub to: Option<civil::Date>,
    pub agency_id: Option<Uuid>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ReportPeriod {
    pub from: Option<civil::Date>,
    pub to: Option<civil::Date>,
    pub timezone: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ReportAgencyHeader {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub short_name: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct StatusCounts {
    pub submitted: i64,
    pub approved: i64,
    pub rejected: i64,
    pub rescheduled: i64,
    pub checked_in: i64,
    pub checked_out: i64,
    pub auto_closed_unreported: i64,
    pub cancelled: i64,
    pub expired: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct AgencyReportTotals {
    pub total_visits: i64,
    pub total_planned_guests: i64,
    pub total_actual_guests: i64,
    pub scheduled_count: i64,
    pub walk_in_count: i64,
    pub individual_count: i64,
    pub group_count: i64,
    pub approved_or_attended_count: i64,
    pub rejected_count: i64,
    pub approval_rate_percent: f64,
    pub auto_closed_unreported_count: i64,
    pub anonymized_count: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct DepartmentReportItem {
    pub department_id: Uuid,
    pub department_name: String,
    pub department_code: String,
    pub total_visits: i64,
    pub scheduled_count: i64,
    pub walk_in_count: i64,
    pub total_actual_guests: i64,
    pub auto_closed_unreported_count: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct LocationReportItem {
    pub location_id: Option<Uuid>,
    pub location_name: String,
    pub total_visits: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct PurposeReportItem {
    pub purpose_category: String,
    pub total_visits: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct DailyReportItem {
    pub date: String,
    pub total_visits: i64,
    pub scheduled_count: i64,
    pub walk_in_count: i64,
    pub checked_in_count: i64,
    pub auto_closed_unreported_count: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct IkmSummaryCard {
    pub respondent_count: i64,
    pub ikm_value: f64,
    pub service_grade: Option<String>,
    pub service_label: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct DepartmentIkmItem {
    pub department_id: Uuid,
    pub department_name: String,
    pub department_code: String,
    pub respondent_count: i64,
    pub ikm_value: f64,
    pub service_grade: Option<String>,
    pub service_label: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct IkmFeedbackItem {
    pub department_name: String,
    pub ikm_value: f64,
    pub service_grade: String,
    pub feedback_comment: String,
    pub submitted_channel: String,
    pub submitted_at: Timestamp,
}

#[derive(Clone, Debug, Serialize)]
pub struct AgencyIkmReport {
    pub agency: ReportAgencyHeader,
    pub period: ReportPeriod,
    pub respondent_count: i64,
    pub eligible_visit_count: i64,
    pub response_rate_percent: f64,
    pub nrr_weighted: f64,
    pub ikm_value: f64,
    pub service_grade: Option<String>,
    pub service_label: String,
    pub elements: Vec<IkmElementBreakdown>,
    pub by_department: Vec<DepartmentIkmItem>,
    pub recent_feedbacks: Vec<IkmFeedbackItem>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AgencyIkmOverviewItem {
    pub agency_id: Uuid,
    pub slug: String,
    pub name: String,
    pub short_name: String,
    pub respondent_count: i64,
    pub eligible_visit_count: i64,
    pub response_rate_percent: f64,
    pub ikm_value: f64,
    pub service_grade: Option<String>,
    pub service_label: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ParentIkmReport {
    pub period: ReportPeriod,
    pub respondent_count: i64,
    pub eligible_visit_count: i64,
    pub response_rate_percent: f64,
    pub nrr_weighted: f64,
    pub ikm_value: f64,
    pub service_grade: Option<String>,
    pub service_label: String,
    pub elements: Vec<IkmElementBreakdown>,
    pub by_agency: Vec<AgencyIkmOverviewItem>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AgencyReportSummary {
    pub agency: ReportAgencyHeader,
    pub period: ReportPeriod,
    pub totals: AgencyReportTotals,
    pub ikm_summary: IkmSummaryCard,
    pub by_status: StatusCounts,
    pub by_department: Vec<DepartmentReportItem>,
    pub by_location: Vec<LocationReportItem>,
    pub by_purpose_category: Vec<PurposeReportItem>,
    pub daily_series: Vec<DailyReportItem>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ParentOverviewTotals {
    pub total_agencies: i64,
    pub active_agencies: i64,
    pub total_visits: i64,
    pub scheduled_count: i64,
    pub walk_in_count: i64,
    pub scheduled_ratio_percent: f64,
    pub walk_in_ratio_percent: f64,
    pub individual_count: i64,
    pub group_count: i64,
    pub total_actual_guests: i64,
    pub auto_closed_unreported_count: i64,
    pub approval_rate_percent: f64,
    pub anonymized_count: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct AgencyOverviewItem {
    pub agency_id: Uuid,
    pub slug: String,
    pub name: String,
    pub short_name: String,
    pub is_active: bool,
    pub total_visits: i64,
    pub scheduled_count: i64,
    pub walk_in_count: i64,
    pub auto_closed_unreported_count: i64,
    pub approved_or_attended_count: i64,
    pub rejected_count: i64,
    pub approval_rate_percent: f64,
    pub total_actual_guests: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ParentReportOverview {
    pub period: ReportPeriod,
    pub totals: ParentOverviewTotals,
    pub ikm_summary: IkmSummaryCard,
    pub by_status: StatusCounts,
    pub by_agency: Vec<AgencyOverviewItem>,
    pub daily_series: Vec<DailyReportItem>,
}

pub struct ExportArtifact {
    pub filename: String,
    pub content_type: &'static str,
    pub bytes: Vec<u8>,
    pub row_count: usize,
    pub include_visitor_details: bool,
    pub period_from: Option<civil::Date>,
    pub period_to: Option<civil::Date>,
}

#[derive(Debug, db::FromRow)]
struct TotalsAggRow {
    total_visits: i64,
    total_planned_guests: i64,
    total_actual_guests: i64,
    scheduled_count: i64,
    walk_in_count: i64,
    individual_count: i64,
    group_count: i64,
    approved_or_attended_count: i64,
    rejected_count: i64,
    auto_closed_unreported_count: i64,
    anonymized_count: i64,
}

#[derive(Debug, db::FromRow)]
struct StatusCountRow {
    status: String,
    total: i64,
}

#[derive(Debug, db::FromRow)]
struct DepartmentAggRow {
    department_id: Uuid,
    department_name: String,
    department_code: String,
    total_visits: i64,
    scheduled_count: i64,
    walk_in_count: i64,
    total_actual_guests: i64,
    auto_closed_unreported_count: i64,
}

#[derive(Debug, db::FromRow)]
struct LocationAggRow {
    location_id: Option<Uuid>,
    location_name: String,
    total_visits: i64,
}

#[derive(Debug, db::FromRow)]
struct PurposeAggRow {
    purpose_category: String,
    total_visits: i64,
}

#[derive(Debug, db::FromRow)]
struct DailyAggRow {
    day: String,
    total_visits: i64,
    scheduled_count: i64,
    walk_in_count: i64,
    checked_in_count: i64,
    auto_closed_unreported_count: i64,
}

#[derive(Debug, db::FromRow)]
struct AgencyMetaRow {
    id: Uuid,
    slug: String,
    name: String,
    short_name: String,
    is_active: bool,
}

#[derive(Debug, db::FromRow)]
struct AgencyVisitAggRow {
    agency_id: Uuid,
    total_visits: i64,
    scheduled_count: i64,
    walk_in_count: i64,
    auto_closed_unreported_count: i64,
    approved_or_attended_count: i64,
    rejected_count: i64,
    total_actual_guests: i64,
}

#[derive(Debug, Default, db::FromRow)]
struct IkmSumsRow {
    respondent_count: i64,
    s1: i64,
    s2: i64,
    s3: i64,
    s4: i64,
    s5: i64,
    s6: i64,
    s7: i64,
    s8: i64,
    s9: i64,
}

impl IkmSumsRow {
    fn sums_array(&self) -> [i64; 9] {
        [
            self.s1, self.s2, self.s3, self.s4, self.s5, self.s6, self.s7, self.s8, self.s9,
        ]
    }
}

#[derive(Debug, db::FromRow)]
struct IkmGroupSumsRow {
    group_id: Uuid,
    group_name: String,
    group_code: String,
    respondent_count: i64,
    s1: i64,
    s2: i64,
    s3: i64,
    s4: i64,
    s5: i64,
    s6: i64,
    s7: i64,
    s8: i64,
    s9: i64,
}

#[derive(Debug, db::FromRow)]
struct IkmFeedbackRow {
    department_name: String,
    ikm_value: f64,
    service_grade: String,
    feedback_comment: String,
    submitted_channel: String,
    submitted_at: Timestamp,
}

#[derive(Debug, db::FromRow)]
struct EligibleCountRow {
    eligible_count: i64,
}

#[derive(Debug, db::FromRow)]
struct AgencyEligibleCountRow {
    agency_id: Uuid,
    eligible_count: i64,
}

#[derive(Debug, Serialize, db::FromRow)]
struct ExportVisitRow {
    id: Uuid,
    purpose_detail: Option<String>,
    has_photo: bool,
    has_letter: bool,
    visit_code: String,
    visit_kind: VisitKind,
    party_type: PartyType,
    status: VisitStatus,
    department_name: String,
    location_name: Option<String>,
    host_name: Option<String>,
    visitor_name: String,
    visitor_origin: Option<String>,
    visitor_phone_masked: Option<String>,
    id_doc_type: Option<IdDocType>,
    id_doc_number_masked: Option<String>,
    planned_guest_count: i32,
    actual_guest_count: Option<i32>,
    purpose_category: String,
    visitor_badge_number: Option<String>,
    scheduled_start_at: Option<Timestamp>,
    scheduled_end_at: Option<Timestamp>,
    checked_in_at: Option<Timestamp>,
    checked_out_at: Option<Timestamp>,
    anonymized_at: Option<Timestamp>,
    created_at: Timestamp,
}

fn validate_and_resolve_range(
    from: Option<civil::Date>,
    to: Option<civil::Date>,
    timezone: &str,
) -> laravel::Result<(Option<Timestamp>, Option<Timestamp>)> {
    if let (Some(f), Some(t)) = (from, to)
        && f > t
    {
        return Err(InvalidInput::new()
            .with("to", "Tanggal akhir harus sama dengan atau setelah tanggal awal.")
            .into());
    }

    let start_ts = match from {
        Some(d) => Some(
            d.at(0, 0, 0, 0)
                .in_tz(timezone)
                .map_err(|_| InvalidInput::new().with("from", "Tanggal awal tidak valid."))?
                .timestamp(),
        ),
        None => None,
    };

    let end_ts = match to {
        Some(d) => {
            let next_day = d
                .tomorrow()
                .map_err(|_| InvalidInput::new().with("to", "Tanggal akhir tidak valid."))?;
            Some(
                next_day
                    .at(0, 0, 0, 0)
                    .in_tz(timezone)
                    .map_err(|_| InvalidInput::new().with("to", "Tanggal akhir tidak valid."))?
                    .timestamp(),
            )
        }
        None => None,
    };

    Ok((start_ts, end_ts))
}

fn apply_agency_filters(
    query: db::Builder,
    agency_id: Uuid,
    filters: &AgencyReportFilters,
    start_ts: Option<Timestamp>,
    end_ts: Option<Timestamp>,
) -> db::Builder {
    query
        .filter(col("v.agency_id").eq(agency_id))
        .when_some(start_ts, |q, ts| {
            q.filter(db::raw!(
                "coalesce(v.scheduled_start_at, v.checked_in_at, v.created_at) >= {ts}"
            ))
        })
        .when_some(end_ts, |q, ts| {
            q.filter(db::raw!(
                "coalesce(v.scheduled_start_at, v.checked_in_at, v.created_at) < {ts}"
            ))
        })
        .when_some(filters.department_id, |q, dept_id| {
            q.filter(col("v.department_id").eq(dept_id))
        })
        .when_some(filters.location_id, |q, loc_id| {
            q.filter(col("v.location_id").eq(loc_id))
        })
        .when_some(filters.visit_kind, |q, kind| q.filter(col("v.visit_kind").eq(kind)))
        .when_some(
            filters.search.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            |q, term| {
                q.filter(db::raw!(
                    "(strpos(lower(v.visit_code), lower({term})) > 0
                      or strpos(lower(v.visitor_name), lower({term})) > 0
                      or strpos(lower(v.visitor_origin), lower({term})) > 0)"
                ))
            },
        )
        .when_some(filters.status, |q, status| q.filter(col("v.status").eq(status)))
}

fn apply_parent_filters(
    query: db::Builder,
    filters: &ParentReportFilters,
    start_ts: Option<Timestamp>,
    end_ts: Option<Timestamp>,
) -> db::Builder {
    query
        .when_some(filters.agency_id, |q, agency_id| {
            q.filter(col("v.agency_id").eq(agency_id))
        })
        .when_some(start_ts, |q, ts| {
            q.filter(db::raw!(
                "coalesce(v.scheduled_start_at, v.checked_in_at, v.created_at) >= {ts}"
            ))
        })
        .when_some(end_ts, |q, ts| {
            q.filter(db::raw!(
                "coalesce(v.scheduled_start_at, v.checked_in_at, v.created_at) < {ts}"
            ))
        })
}

fn build_status_counts(rows: Vec<StatusCountRow>) -> StatusCounts {
    let mut counts = StatusCounts::default();
    for row in rows {
        match row.status.as_str() {
            "submitted" => counts.submitted = row.total,
            "approved" => counts.approved = row.total,
            "rejected" => counts.rejected = row.total,
            "rescheduled" => counts.rescheduled = row.total,
            "checked_in" => counts.checked_in = row.total,
            "checked_out" => counts.checked_out = row.total,
            "auto_closed_unreported" => counts.auto_closed_unreported = row.total,
            "cancelled" => counts.cancelled = row.total,
            "expired" => counts.expired = row.total,
            _ => {}
        }
    }
    counts
}

fn round_percent(numerator: i64, denominator: i64) -> f64 {
    if denominator <= 0 {
        return 0.0;
    }
    #[allow(clippy::cast_precision_loss)]
    let ratio = (numerator as f64 / denominator as f64) * 100.0;
    (ratio * 100.0).round() / 100.0
}

pub async fn build_agency_report_summary(
    agency: &Agency,
    filters: &AgencyReportFilters,
) -> laravel::Result<AgencyReportSummary> {
    let timezone = resolve_timezone(&agency.operating_hours_json);
    let (start_ts, end_ts) = validate_and_resolve_range(filters.from, filters.to, &timezone)?;

    let totals_row: TotalsAggRow = apply_agency_filters(db::table("visits as v"), agency.id, filters, start_ts, end_ts)
        .select([
            db::raw!("count(*)::bigint").alias("total_visits"),
            db::raw!("coalesce(sum(v.planned_guest_count), 0)::bigint").alias("total_planned_guests"),
            db::raw!("coalesce(sum(coalesce(v.actual_guest_count, 0)), 0)::bigint").alias("total_actual_guests"),
            db::raw!("count(*) filter (where v.visit_kind = 'scheduled')::bigint").alias("scheduled_count"),
            db::raw!("count(*) filter (where v.visit_kind = 'walk_in')::bigint").alias("walk_in_count"),
            db::raw!("count(*) filter (where v.party_type = 'individual')::bigint").alias("individual_count"),
            db::raw!("count(*) filter (where v.party_type = 'group')::bigint").alias("group_count"),
            db::raw!(
                "count(*) filter (where v.visit_kind = 'scheduled' and v.status in ('approved','checked_in','checked_out','auto_closed_unreported'))::bigint"
            )
            .alias("approved_or_attended_count"),
            db::raw!("count(*) filter (where v.visit_kind = 'scheduled' and v.status = 'rejected')::bigint")
                .alias("rejected_count"),
            db::raw!("count(*) filter (where v.status = 'auto_closed_unreported')::bigint")
                .alias("auto_closed_unreported_count"),
            db::raw!("count(*) filter (where v.anonymized_at is not null)::bigint").alias("anonymized_count"),
        ])
        .first()
        .await?
        .unwrap_or(TotalsAggRow {
            total_visits: 0,
            total_planned_guests: 0,
            total_actual_guests: 0,
            scheduled_count: 0,
            walk_in_count: 0,
            individual_count: 0,
            group_count: 0,
            approved_or_attended_count: 0,
            rejected_count: 0,
            auto_closed_unreported_count: 0,
            anonymized_count: 0,
        });

    let status_rows: Vec<StatusCountRow> =
        apply_agency_filters(db::table("visits as v"), agency.id, filters, start_ts, end_ts)
            .select((
                col("v.status").alias("status"),
                db::raw!("count(*)::bigint").alias("total"),
            ))
            .group_by(["v.status"])
            .get()
            .await?;

    let dept_rows: Vec<DepartmentAggRow> =
        apply_agency_filters(db::table("visits as v"), agency.id, filters, start_ts, end_ts)
            .join("departments as d", col("d.id").eq(col("v.department_id")))
            .select([
                col("v.department_id").alias("department_id"),
                col("d.name").alias("department_name"),
                col("d.code").alias("department_code"),
                db::raw!("count(*)::bigint").alias("total_visits"),
                db::raw!("count(*) filter (where v.visit_kind = 'scheduled')::bigint").alias("scheduled_count"),
                db::raw!("count(*) filter (where v.visit_kind = 'walk_in')::bigint").alias("walk_in_count"),
                db::raw!("coalesce(sum(coalesce(v.actual_guest_count, 0)), 0)::bigint").alias("total_actual_guests"),
                db::raw!("count(*) filter (where v.status = 'auto_closed_unreported')::bigint")
                    .alias("auto_closed_unreported_count"),
            ])
            .group_by(["v.department_id", "d.name", "d.code"])
            .order_by(db::raw!("count(*)").desc())
            .order_by("d.name")
            .get()
            .await?;

    let location_rows: Vec<LocationAggRow> =
        apply_agency_filters(db::table("visits as v"), agency.id, filters, start_ts, end_ts)
            .left_join("locations as l", col("l.id").eq(col("v.location_id")))
            .select((
                col("v.location_id").alias("location_id"),
                db::raw!("coalesce(l.name, 'Belum Ditentukan')").alias("location_name"),
                db::raw!("count(*)::bigint").alias("total_visits"),
            ))
            .group_by(["v.location_id", "l.name"])
            .order_by(db::raw!("count(*)").desc())
            .get()
            .await?;

    let purpose_rows: Vec<PurposeAggRow> =
        apply_agency_filters(db::table("visits as v"), agency.id, filters, start_ts, end_ts)
            .select((
                col("v.purpose_category").alias("purpose_category"),
                db::raw!("count(*)::bigint").alias("total_visits"),
            ))
            .group_by(["v.purpose_category"])
            .order_by(db::raw!("count(*)").desc())
            .order_by("v.purpose_category")
            .get()
            .await?;

    let tz_ref = timezone.as_str();
    let day_expr = format!(
        "(coalesce(v.scheduled_start_at, v.checked_in_at, v.created_at) at time zone '{}')::date::text",
        tz_ref.replace('\'', "")
    );
    let daily_rows: Vec<DailyAggRow> =
        apply_agency_filters(db::table("visits as v"), agency.id, filters, start_ts, end_ts)
            .select([
                db::raw!(db::AssertSqlSafe(day_expr.clone())).alias("day"),
                db::raw!("count(*)::bigint").alias("total_visits"),
                db::raw!("count(*) filter (where v.visit_kind = 'scheduled')::bigint").alias("scheduled_count"),
                db::raw!("count(*) filter (where v.visit_kind = 'walk_in')::bigint").alias("walk_in_count"),
                db::raw!(
                    "count(*) filter (where v.status in ('checked_in','checked_out','auto_closed_unreported'))::bigint"
                )
                .alias("checked_in_count"),
                db::raw!("count(*) filter (where v.status = 'auto_closed_unreported')::bigint")
                    .alias("auto_closed_unreported_count"),
            ])
            .group_by([db::raw!(db::AssertSqlSafe(day_expr.clone()))])
            .order_by(db::raw!(db::AssertSqlSafe(day_expr)))
            .get()
            .await?;

    let approval_rate = round_percent(
        totals_row.approved_or_attended_count,
        totals_row.approved_or_attended_count + totals_row.rejected_count,
    );

    let ikm_sums_row: IkmSumsRow = select_ikm_sums(apply_survey_agency_filters(
        db::table("visit_surveys as vs"),
        Some(agency.id),
        filters.department_id,
        start_ts,
        end_ts,
    ))
    .first()
    .await?
    .unwrap_or_default();
    let ikm_agg = aggregate_ikm_from_sums(ikm_sums_row.respondent_count, ikm_sums_row.sums_array());

    Ok(AgencyReportSummary {
        agency: ReportAgencyHeader {
            id: agency.id,
            slug: agency.slug.clone(),
            name: agency.name.clone(),
            short_name: agency.short_name.clone(),
        },
        period: ReportPeriod {
            from: filters.from,
            to: filters.to,
            timezone,
        },
        totals: AgencyReportTotals {
            total_visits: totals_row.total_visits,
            total_planned_guests: totals_row.total_planned_guests,
            total_actual_guests: totals_row.total_actual_guests,
            scheduled_count: totals_row.scheduled_count,
            walk_in_count: totals_row.walk_in_count,
            individual_count: totals_row.individual_count,
            group_count: totals_row.group_count,
            approved_or_attended_count: totals_row.approved_or_attended_count,
            rejected_count: totals_row.rejected_count,
            approval_rate_percent: approval_rate,
            auto_closed_unreported_count: totals_row.auto_closed_unreported_count,
            anonymized_count: totals_row.anonymized_count,
        },
        ikm_summary: IkmSummaryCard {
            respondent_count: ikm_agg.respondent_count,
            ikm_value: ikm_agg.ikm_value,
            service_grade: ikm_agg.service_grade,
            service_label: ikm_agg.service_label,
        },
        by_status: build_status_counts(status_rows),
        by_department: dept_rows
            .into_iter()
            .map(|r| DepartmentReportItem {
                department_id: r.department_id,
                department_name: r.department_name,
                department_code: r.department_code,
                total_visits: r.total_visits,
                scheduled_count: r.scheduled_count,
                walk_in_count: r.walk_in_count,
                total_actual_guests: r.total_actual_guests,
                auto_closed_unreported_count: r.auto_closed_unreported_count,
            })
            .collect(),
        by_location: location_rows
            .into_iter()
            .map(|r| LocationReportItem {
                location_id: r.location_id,
                location_name: r.location_name,
                total_visits: r.total_visits,
            })
            .collect(),
        by_purpose_category: purpose_rows
            .into_iter()
            .map(|r| PurposeReportItem {
                purpose_category: r.purpose_category,
                total_visits: r.total_visits,
            })
            .collect(),
        daily_series: daily_rows
            .into_iter()
            .map(|r| DailyReportItem {
                date: r.day,
                total_visits: r.total_visits,
                scheduled_count: r.scheduled_count,
                walk_in_count: r.walk_in_count,
                checked_in_count: r.checked_in_count,
                auto_closed_unreported_count: r.auto_closed_unreported_count,
            })
            .collect(),
    })
}

pub async fn build_parent_report_overview(filters: &ParentReportFilters) -> laravel::Result<ParentReportOverview> {
    let timezone = "Asia/Jakarta".to_owned();
    let (start_ts, end_ts) = validate_and_resolve_range(filters.from, filters.to, &timezone)?;

    let agencies: Vec<AgencyMetaRow> = db::table("agencies")
        .select(["id", "slug", "name", "short_name", "is_active"])
        .when_some(filters.agency_id, |q, id| q.filter(col("id").eq(id)))
        .order_by("name")
        .get()
        .await?;

    let total_agencies = i64::try_from(agencies.len()).unwrap_or(i64::MAX);
    let active_agencies = i64::try_from(agencies.iter().filter(|a| a.is_active).count()).unwrap_or(i64::MAX);

    let totals_row: TotalsAggRow = apply_parent_filters(db::table("visits as v"), filters, start_ts, end_ts)
        .select([
            db::raw!("count(*)::bigint").alias("total_visits"),
            db::raw!("coalesce(sum(v.planned_guest_count), 0)::bigint").alias("total_planned_guests"),
            db::raw!("coalesce(sum(coalesce(v.actual_guest_count, 0)), 0)::bigint").alias("total_actual_guests"),
            db::raw!("count(*) filter (where v.visit_kind = 'scheduled')::bigint").alias("scheduled_count"),
            db::raw!("count(*) filter (where v.visit_kind = 'walk_in')::bigint").alias("walk_in_count"),
            db::raw!("count(*) filter (where v.party_type = 'individual')::bigint").alias("individual_count"),
            db::raw!("count(*) filter (where v.party_type = 'group')::bigint").alias("group_count"),
            db::raw!(
                "count(*) filter (where v.visit_kind = 'scheduled' and v.status in ('approved','checked_in','checked_out','auto_closed_unreported'))::bigint"
            )
            .alias("approved_or_attended_count"),
            db::raw!("count(*) filter (where v.visit_kind = 'scheduled' and v.status = 'rejected')::bigint")
                .alias("rejected_count"),
            db::raw!("count(*) filter (where v.status = 'auto_closed_unreported')::bigint")
                .alias("auto_closed_unreported_count"),
            db::raw!("count(*) filter (where v.anonymized_at is not null)::bigint").alias("anonymized_count"),
        ])
        .first()
        .await?
        .unwrap_or(TotalsAggRow {
            total_visits: 0,
            total_planned_guests: 0,
            total_actual_guests: 0,
            scheduled_count: 0,
            walk_in_count: 0,
            individual_count: 0,
            group_count: 0,
            approved_or_attended_count: 0,
            rejected_count: 0,
            auto_closed_unreported_count: 0,
            anonymized_count: 0,
        });

    let status_rows: Vec<StatusCountRow> = apply_parent_filters(db::table("visits as v"), filters, start_ts, end_ts)
        .select((
            col("v.status").alias("status"),
            db::raw!("count(*)::bigint").alias("total"),
        ))
        .group_by(["v.status"])
        .get()
        .await?;

    let per_agency_rows: Vec<AgencyVisitAggRow> =
        apply_parent_filters(db::table("visits as v"), filters, start_ts, end_ts)
            .select([
                col("v.agency_id").alias("agency_id"),
                db::raw!("count(*)::bigint").alias("total_visits"),
                db::raw!("count(*) filter (where v.visit_kind = 'scheduled')::bigint").alias("scheduled_count"),
                db::raw!("count(*) filter (where v.visit_kind = 'walk_in')::bigint").alias("walk_in_count"),
                db::raw!("count(*) filter (where v.status = 'auto_closed_unreported')::bigint")
                    .alias("auto_closed_unreported_count"),
                db::raw!(
                    "count(*) filter (where v.visit_kind = 'scheduled' and v.status in ('approved','checked_in','checked_out','auto_closed_unreported'))::bigint"
                )
                .alias("approved_or_attended_count"),
                db::raw!("count(*) filter (where v.visit_kind = 'scheduled' and v.status = 'rejected')::bigint")
                    .alias("rejected_count"),
                db::raw!("coalesce(sum(coalesce(v.actual_guest_count, 0)), 0)::bigint").alias("total_actual_guests"),
            ])
            .group_by(["v.agency_id"])
            .get()
            .await?;

    let agg_by_agency: BTreeMap<Uuid, AgencyVisitAggRow> =
        per_agency_rows.into_iter().map(|r| (r.agency_id, r)).collect();

    let mut by_agency: Vec<AgencyOverviewItem> = agencies
        .into_iter()
        .map(|ag| {
            let agg = agg_by_agency.get(&ag.id);
            let total_visits = agg.map_or(0, |a| a.total_visits);
            let scheduled_count = agg.map_or(0, |a| a.scheduled_count);
            let walk_in_count = agg.map_or(0, |a| a.walk_in_count);
            let auto_closed_unreported_count = agg.map_or(0, |a| a.auto_closed_unreported_count);
            let approved_or_attended_count = agg.map_or(0, |a| a.approved_or_attended_count);
            let rejected_count = agg.map_or(0, |a| a.rejected_count);
            let total_actual_guests = agg.map_or(0, |a| a.total_actual_guests);
            let approval_rate_percent =
                round_percent(approved_or_attended_count, approved_or_attended_count + rejected_count);

            AgencyOverviewItem {
                agency_id: ag.id,
                slug: ag.slug,
                name: ag.name,
                short_name: ag.short_name,
                is_active: ag.is_active,
                total_visits,
                scheduled_count,
                walk_in_count,
                auto_closed_unreported_count,
                approved_or_attended_count,
                rejected_count,
                approval_rate_percent,
                total_actual_guests,
            }
        })
        .collect();

    by_agency.sort_by(|a, b| b.total_visits.cmp(&a.total_visits).then_with(|| a.name.cmp(&b.name)));

    let day_expr =
        "(coalesce(v.scheduled_start_at, v.checked_in_at, v.created_at) at time zone 'Asia/Jakarta')::date::text";
    let daily_rows: Vec<DailyAggRow> = apply_parent_filters(db::table("visits as v"), filters, start_ts, end_ts)
        .select([
            db::raw!(day_expr).alias("day"),
            db::raw!("count(*)::bigint").alias("total_visits"),
            db::raw!("count(*) filter (where v.visit_kind = 'scheduled')::bigint").alias("scheduled_count"),
            db::raw!("count(*) filter (where v.visit_kind = 'walk_in')::bigint").alias("walk_in_count"),
            db::raw!(
                "count(*) filter (where v.status in ('checked_in','checked_out','auto_closed_unreported'))::bigint"
            )
            .alias("checked_in_count"),
            db::raw!("count(*) filter (where v.status = 'auto_closed_unreported')::bigint")
                .alias("auto_closed_unreported_count"),
        ])
        .group_by([db::raw!(day_expr)])
        .order_by(db::raw!(day_expr))
        .get()
        .await?;

    let approval_rate = round_percent(
        totals_row.approved_or_attended_count,
        totals_row.approved_or_attended_count + totals_row.rejected_count,
    );

    let ikm_sums_row: IkmSumsRow = select_ikm_sums(apply_survey_agency_filters(
        db::table("visit_surveys as vs"),
        filters.agency_id,
        None,
        start_ts,
        end_ts,
    ))
    .first()
    .await?
    .unwrap_or_default();
    let ikm_agg = aggregate_ikm_from_sums(ikm_sums_row.respondent_count, ikm_sums_row.sums_array());

    Ok(ParentReportOverview {
        period: ReportPeriod {
            from: filters.from,
            to: filters.to,
            timezone,
        },
        totals: ParentOverviewTotals {
            total_agencies,
            active_agencies,
            total_visits: totals_row.total_visits,
            scheduled_count: totals_row.scheduled_count,
            walk_in_count: totals_row.walk_in_count,
            scheduled_ratio_percent: round_percent(totals_row.scheduled_count, totals_row.total_visits),
            walk_in_ratio_percent: round_percent(totals_row.walk_in_count, totals_row.total_visits),
            individual_count: totals_row.individual_count,
            group_count: totals_row.group_count,
            total_actual_guests: totals_row.total_actual_guests,
            auto_closed_unreported_count: totals_row.auto_closed_unreported_count,
            approval_rate_percent: approval_rate,
            anonymized_count: totals_row.anonymized_count,
        },
        ikm_summary: IkmSummaryCard {
            respondent_count: ikm_agg.respondent_count,
            ikm_value: ikm_agg.ikm_value,
            service_grade: ikm_agg.service_grade,
            service_label: ikm_agg.service_label,
        },
        by_status: build_status_counts(status_rows),
        by_agency,
        daily_series: daily_rows
            .into_iter()
            .map(|r| DailyReportItem {
                date: r.day,
                total_visits: r.total_visits,
                scheduled_count: r.scheduled_count,
                walk_in_count: r.walk_in_count,
                checked_in_count: r.checked_in_count,
                auto_closed_unreported_count: r.auto_closed_unreported_count,
            })
            .collect(),
    })
}

fn visit_rows_query(agency: &Agency, filters: &AgencyReportFilters) -> laravel::Result<db::Builder> {
    let timezone = resolve_timezone(&agency.operating_hours_json);
    let (start_ts, end_ts) = validate_and_resolve_range(filters.from, filters.to, &timezone)?;

    Ok(
        apply_agency_filters(db::table("visits as v"), agency.id, filters, start_ts, end_ts)
            .join("departments as d", col("d.id").eq(col("v.department_id")))
            .left_join("locations as l", col("l.id").eq(col("v.location_id")))
            .left_join("users as u", col("u.id").eq(col("v.host_user_id")))
            .select([
                col("v.id").alias("id"),
                col("v.purpose_detail").alias("purpose_detail"),
                col("v.visit_code").alias("visit_code"),
                col("v.visit_kind").alias("visit_kind"),
                col("v.party_type").alias("party_type"),
                col("v.status").alias("status"),
                col("d.name").alias("department_name"),
                col("l.name").alias("location_name"),
                col("u.full_name").alias("host_name"),
                col("v.visitor_name").alias("visitor_name"),
                col("v.visitor_origin").alias("visitor_origin"),
                col("v.visitor_phone_masked").alias("visitor_phone_masked"),
                col("v.id_doc_type").alias("id_doc_type"),
                col("v.id_doc_number_masked").alias("id_doc_number_masked"),
                col("v.planned_guest_count").alias("planned_guest_count"),
                col("v.actual_guest_count").alias("actual_guest_count"),
                col("v.purpose_category").alias("purpose_category"),
                col("v.visitor_badge_number").alias("visitor_badge_number"),
                col("v.scheduled_start_at").alias("scheduled_start_at"),
                col("v.scheduled_end_at").alias("scheduled_end_at"),
                col("v.checked_in_at").alias("checked_in_at"),
                col("v.checked_out_at").alias("checked_out_at"),
                col("v.anonymized_at").alias("anonymized_at"),
                col("v.created_at").alias("created_at"),
            ])
            .add_select([
                db::raw!("v.photo_object_key is not null").alias("has_photo"),
                db::raw!("v.letter_object_key is not null").alias("has_letter"),
            ]),
    )
}

pub async fn logbook_page(
    agency: &Agency,
    filters: &AgencyReportFilters,
    page: u32,
) -> laravel::Result<serde_json::Value> {
    const SIZE: u64 = 10;
    let timezone = resolve_timezone(&agency.operating_hours_json);
    let mut rows: Vec<ExportVisitRow> = visit_rows_query(agency, filters)?
        .order_by(db::raw!("coalesce(v.scheduled_start_at, v.checked_in_at, v.created_at)").desc())
        .order_by(col("v.id").desc())
        .offset(u64::from(page - 1) * SIZE)
        .limit(SIZE + 1)
        .get()
        .await?;
    let has_next = rows.len() > SIZE as usize;
    rows.truncate(SIZE as usize);
    let data: Vec<_> = rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "visit": row, "date": format_visit_date_cell(row, &timezone),
                "arrival": row.checked_in_at.map(|ts| format_ts_datetime(ts, &timezone)),
                "departure": row.checked_out_at.map(|ts| format_ts_datetime(ts, &timezone)),
                "schedule": format_schedule_window_cell(row, &timezone),
            })
        })
        .collect();
    Ok(serde_json::json!({"data": data, "page": page, "size": SIZE, "has_next": has_next, "timezone": timezone}))
}

async fn load_export_visit_rows(
    agency: &Agency,
    filters: &AgencyReportFilters,
) -> laravel::Result<Vec<ExportVisitRow>> {
    visit_rows_query(agency, filters)?
        .order_by(db::raw!("coalesce(v.scheduled_start_at, v.checked_in_at, v.created_at)").asc())
        .order_by(col("v.id").asc())
        .limit(MAX_EXPORT_ROWS)
        .get()
        .await
}

fn sanitize_spreadsheet_text(raw: &str) -> String {
    if raw.len() > 1
        && let Some(first) = raw.chars().next()
        && matches!(first, '=' | '+' | '-' | '@' | '\t' | '\r')
    {
        return format!("'{raw}");
    }
    raw.to_owned()
}

fn kind_label(kind: VisitKind) -> &'static str {
    match kind {
        VisitKind::Scheduled => "Terjadwal",
        VisitKind::WalkIn => "Tamu Langsung",
    }
}

fn party_label(party: PartyType) -> &'static str {
    match party {
        PartyType::Individual => "Individu",
        PartyType::Group => "Rombongan",
    }
}

fn status_label(status: VisitStatus) -> &'static str {
    match status {
        VisitStatus::Submitted => "Menunggu Persetujuan",
        VisitStatus::Approved => "Disetujui",
        VisitStatus::Rejected => "Ditolak",
        VisitStatus::Rescheduled => "Jadwal Ulang",
        VisitStatus::CheckedIn => "Sedang Berkunjung",
        VisitStatus::CheckedOut => "Selesai",
        VisitStatus::AutoClosedUnreported => "Belum Lapor Pulang",
        VisitStatus::Cancelled => "Dibatalkan",
        VisitStatus::Expired => "Kedaluwarsa",
    }
}

fn doc_type_label(doc_type: Option<IdDocType>) -> &'static str {
    match doc_type {
        Some(IdDocType::Ktp) => "KTP",
        Some(IdDocType::Sim) => "SIM",
        Some(IdDocType::Paspor) => "Paspor",
        Some(IdDocType::KartuPegawai) => "Kartu Pegawai",
        Some(IdDocType::Lainnya) => "Lainnya",
        None => "-",
    }
}

fn format_ts_date(ts: Timestamp, tz: &str) -> String {
    let zoned = ts.in_tz(tz).unwrap_or_else(|_| ts.in_tz("UTC").expect("UTC valid"));
    zoned.format("%Y-%m-%d").to_string()
}

fn format_ts_time(ts: Timestamp, tz: &str) -> String {
    let zoned = ts.in_tz(tz).unwrap_or_else(|_| ts.in_tz("UTC").expect("UTC valid"));
    zoned.format("%H:%M").to_string()
}

fn format_ts_datetime(ts: Timestamp, tz: &str) -> String {
    let zoned = ts.in_tz(tz).unwrap_or_else(|_| ts.in_tz("UTC").expect("UTC valid"));
    zoned.format("%Y-%m-%d %H:%M").to_string()
}

fn format_visit_date_cell(row: &ExportVisitRow, tz: &str) -> String {
    let ref_ts = row.scheduled_start_at.or(row.checked_in_at).unwrap_or(row.created_at);
    format_ts_date(ref_ts, tz)
}

fn format_schedule_window_cell(row: &ExportVisitRow, tz: &str) -> String {
    match (row.scheduled_start_at, row.scheduled_end_at) {
        (Some(s), Some(e)) => format!("{} - {}", format_ts_time(s, tz), format_ts_time(e, tz)),
        (Some(s), None) => format_ts_time(s, tz),
        _ => "-".to_owned(),
    }
}

fn build_export_filename(agency: &Agency, filters: &AgencyReportFilters, format: ExportFormat) -> String {
    let stamp = laravel::now()
        .in_tz(&resolve_timezone(&agency.operating_hours_json))
        .unwrap_or_else(|_| laravel::now())
        .format("%Y%m%d");
    let suffix = match (filters.from, filters.to) {
        (Some(f), Some(t)) => format!("{f}_{t}"),
        (Some(f), None) => format!("dari_{f}"),
        (None, Some(t)) => format!("sd_{t}"),
        (None, None) => stamp.to_string(),
    };
    format!("laporan-kunjungan-{}-{suffix}.{}", agency.slug, format.extension())
}

pub async fn generate_agency_report_export(
    agency: &Agency,
    user: &User,
    filters: &AgencyReportFilters,
    format: ExportFormat,
) -> laravel::Result<ExportArtifact> {
    let include_visitor_details = user.role == UserRole::AgencyAdmin;
    let summary = build_agency_report_summary(agency, filters).await?;
    let rows = if include_visitor_details {
        load_export_visit_rows(agency, filters).await?
    } else {
        Vec::new()
    };

    let row_count = rows.len();
    let filename = build_export_filename(agency, filters, format);

    let bytes = match format {
        ExportFormat::Csv => render_csv(&summary, &rows, include_visitor_details)?,
        ExportFormat::Xlsx => render_xlsx(agency, &summary, &rows, include_visitor_details)?,
        ExportFormat::Pdf => render_pdf(agency, &summary, &rows, include_visitor_details).await?,
    };

    Ok(ExportArtifact {
        filename,
        content_type: format.content_type(),
        bytes,
        row_count,
        include_visitor_details,
        period_from: filters.from,
        period_to: filters.to,
    })
}

fn render_csv(
    summary: &AgencyReportSummary,
    rows: &[ExportVisitRow],
    include_visitor_details: bool,
) -> laravel::Result<Vec<u8>> {
    let mut wtr = csv::Writer::from_writer(Vec::new());
    let tz = summary.period.timezone.as_str();

    if include_visitor_details {
        wtr.write_record([
            "visit_code",
            "tanggal_kunjungan",
            "jam_jadwal",
            "jenis_kunjungan",
            "tipe_tamu",
            "status",
            "unit_kerja",
            "lokasi",
            "tuan_rumah",
            "nama_tamu",
            "asal_instansi",
            "telepon_terlindungi",
            "jenis_identitas",
            "nomor_identitas_terlindungi",
            "jumlah_rencana",
            "jumlah_aktual",
            "kategori_tujuan",
            "kartu_tamu",
            "waktu_check_in",
            "waktu_check_out",
            "status_anonimisasi",
        ])?;

        for row in rows {
            wtr.write_record([
                sanitize_spreadsheet_text(&row.visit_code),
                format_visit_date_cell(row, tz),
                format_schedule_window_cell(row, tz),
                kind_label(row.visit_kind).to_owned(),
                party_label(row.party_type).to_owned(),
                status_label(row.status).to_owned(),
                sanitize_spreadsheet_text(&row.department_name),
                sanitize_spreadsheet_text(row.location_name.as_deref().unwrap_or("-")),
                sanitize_spreadsheet_text(row.host_name.as_deref().unwrap_or("-")),
                sanitize_spreadsheet_text(&row.visitor_name),
                sanitize_spreadsheet_text(row.visitor_origin.as_deref().unwrap_or("-")),
                row.visitor_phone_masked.as_deref().unwrap_or("-").to_owned(),
                doc_type_label(row.id_doc_type).to_owned(),
                row.id_doc_number_masked.as_deref().unwrap_or("-").to_owned(),
                row.planned_guest_count.to_string(),
                row.actual_guest_count.map_or_else(|| "-".to_owned(), |v| v.to_string()),
                sanitize_spreadsheet_text(&row.purpose_category),
                sanitize_spreadsheet_text(row.visitor_badge_number.as_deref().unwrap_or("-")),
                row.checked_in_at
                    .map_or_else(|| "-".to_owned(), |ts| format_ts_datetime(ts, tz)),
                row.checked_out_at
                    .map_or_else(|| "-".to_owned(), |ts| format_ts_datetime(ts, tz)),
                if row.anonymized_at.is_some() {
                    "Teranonimkan".to_owned()
                } else {
                    "Aktif".to_owned()
                },
            ])?;
        }
    } else {
        wtr.write_record([
            "bagian",
            "kategori",
            "total_kunjungan",
            "terjadwal",
            "walk_in",
            "tamu_aktual",
            "belum_lapor_pulang",
        ])?;

        wtr.write_record([
            "RINGKASAN".to_owned(),
            "Total OPD".to_owned(),
            summary.totals.total_visits.to_string(),
            summary.totals.scheduled_count.to_string(),
            summary.totals.walk_in_count.to_string(),
            summary.totals.total_actual_guests.to_string(),
            summary.totals.auto_closed_unreported_count.to_string(),
        ])?;

        for dept in &summary.by_department {
            wtr.write_record([
                "UNIT_KERJA".to_owned(),
                sanitize_spreadsheet_text(&dept.department_name),
                dept.total_visits.to_string(),
                dept.scheduled_count.to_string(),
                dept.walk_in_count.to_string(),
                dept.total_actual_guests.to_string(),
                dept.auto_closed_unreported_count.to_string(),
            ])?;
        }

        for day in &summary.daily_series {
            wtr.write_record([
                "HARIAN".to_owned(),
                day.date.clone(),
                day.total_visits.to_string(),
                day.scheduled_count.to_string(),
                day.walk_in_count.to_string(),
                day.checked_in_count.to_string(),
                day.auto_closed_unreported_count.to_string(),
            ])?;
        }
    }

    wtr.flush()?;
    wtr.into_inner().map_err(|err| laravel::Error::new(500, err))
}

struct LetterheadText {
    line_1: String,
    line_2: String,
    address: String,
    contact: String,
    footer_note: String,
}

fn extract_letterhead(agency: &Agency) -> LetterheadText {
    let lh = &agency.letterhead_json;
    let pick = |keys: &[&str]| -> Option<String> {
        for key in keys {
            if let Some(val) = lh.get(*key).and_then(|v| v.as_str()) {
                let trimmed = val.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_owned());
                }
            }
        }
        None
    };

    let line_1 = pick(&["header_line_1", "institution", "title"])
        .unwrap_or_else(|| "PEMERINTAH DAERAH / INSTANSI PEMERINTAH".to_owned());
    let line_2 = pick(&["header_line_2", "agency_name", "subtitle"]).unwrap_or_else(|| agency.name.clone());
    let address = pick(&["address", "alamat"]).unwrap_or_default();

    let mut contact_parts = Vec::new();
    if let Some(phone) = pick(&["phone", "telepon", "telp"]) {
        contact_parts.push(format!("Telp. {phone}"));
    }
    if let Some(email) = pick(&["email"]) {
        contact_parts.push(format!("Email: {email}"));
    }
    if let Some(website) = pick(&["website", "web"]) {
        contact_parts.push(website);
    }
    let contact = contact_parts.join("  |  ");
    let footer_note = pick(&["footer_note"]).unwrap_or_else(|| {
        "Dokumen resmi Batamu — Data pribadi terlindungi sesuai UU No. 27 Tahun 2022 (UU PDP)."
            .to_owned()
    });

    LetterheadText {
        line_1,
        line_2,
        address,
        contact,
        footer_note,
    }
}

fn period_label(summary: &AgencyReportSummary) -> String {
    match (summary.period.from, summary.period.to) {
        (Some(f), Some(t)) => format!("{f} s.d. {t} ({})", summary.period.timezone),
        (Some(f), None) => format!("Mulai {f} ({})", summary.period.timezone),
        (None, Some(t)) => format!("Sampai {t} ({})", summary.period.timezone),
        (None, None) => format!("Seluruh Periode ({})", summary.period.timezone),
    }
}

fn render_xlsx(
    agency: &Agency,
    summary: &AgencyReportSummary,
    rows: &[ExportVisitRow],
    include_visitor_details: bool,
) -> laravel::Result<Vec<u8>> {
    let mut workbook = Workbook::new();
    let letterhead = extract_letterhead(agency);
    let tz = summary.period.timezone.as_str();

    let title_fmt = Format::new().set_bold().set_font_size(13);
    let subtitle_fmt = Format::new().set_bold().set_font_size(11);
    let header_fmt = Format::new()
        .set_bold()
        .set_font_color(Color::White)
        .set_background_color(Color::RGB(0x1E3A8A))
        .set_border(FormatBorder::Thin)
        .set_align(FormatAlign::Left);
    let cell_fmt = Format::new().set_border(FormatBorder::Thin);
    let num_fmt = Format::new()
        .set_border(FormatBorder::Thin)
        .set_align(FormatAlign::Right);

    let sheet_summary = workbook.add_worksheet();
    sheet_summary.set_name("Ringkasan")?;
    sheet_summary.set_column_width(0, 30.0)?;
    sheet_summary.set_column_width(1, 20.0)?;
    sheet_summary.set_column_width(2, 18.0)?;
    sheet_summary.set_column_width(3, 18.0)?;
    sheet_summary.set_column_width(4, 20.0)?;
    sheet_summary.set_column_width(5, 22.0)?;

    sheet_summary.write_string_with_format(0, 0, &letterhead.line_1, &subtitle_fmt)?;
    sheet_summary.write_string_with_format(1, 0, &letterhead.line_2, &title_fmt)?;
    if !letterhead.address.is_empty() {
        sheet_summary.write_string(2, 0, &letterhead.address)?;
    }
    sheet_summary.write_string(3, 0, format!("Periode: {}", period_label(summary)))?;

    let mut r = 5u32;
    sheet_summary.write_string_with_format(r, 0, "Metrik Kunjungan", &header_fmt)?;
    sheet_summary.write_string_with_format(r, 1, "Nilai", &header_fmt)?;
    r += 1;

    let kpis: [(&str, i64); 8] = [
        ("Total Kunjungan", summary.totals.total_visits),
        ("Kunjungan Terjadwal", summary.totals.scheduled_count),
        ("Tamu Langsung (Walk-in)", summary.totals.walk_in_count),
        ("Individu", summary.totals.individual_count),
        ("Rombongan", summary.totals.group_count),
        ("Total Tamu Hadir Aktual", summary.totals.total_actual_guests),
        ("Belum Lapor Pulang", summary.totals.auto_closed_unreported_count),
        ("Terdampak Anonimisasi UU PDP", summary.totals.anonymized_count),
    ];
    for (label, val) in kpis {
        sheet_summary.write_string_with_format(r, 0, label, &cell_fmt)?;
        #[allow(clippy::cast_precision_loss)]
        sheet_summary.write_number_with_format(r, 1, val as f64, &num_fmt)?;
        r += 1;
    }
    sheet_summary.write_string_with_format(r, 0, "Tingkat Persetujuan (%)", &cell_fmt)?;
    sheet_summary.write_number_with_format(r, 1, summary.totals.approval_rate_percent, &num_fmt)?;
    r += 2;

    sheet_summary.write_string_with_format(r, 0, "Unit Kerja", &header_fmt)?;
    sheet_summary.write_string_with_format(r, 1, "Kode", &header_fmt)?;
    sheet_summary.write_string_with_format(r, 2, "Total Kunjungan", &header_fmt)?;
    sheet_summary.write_string_with_format(r, 3, "Terjadwal", &header_fmt)?;
    sheet_summary.write_string_with_format(r, 4, "Walk-in", &header_fmt)?;
    sheet_summary.write_string_with_format(r, 5, "Tamu Aktual", &header_fmt)?;
    r += 1;

    for dept in &summary.by_department {
        sheet_summary.write_string_with_format(r, 0, sanitize_spreadsheet_text(&dept.department_name), &cell_fmt)?;
        sheet_summary.write_string_with_format(r, 1, sanitize_spreadsheet_text(&dept.department_code), &cell_fmt)?;
        #[allow(clippy::cast_precision_loss)]
        {
            sheet_summary.write_number_with_format(r, 2, dept.total_visits as f64, &num_fmt)?;
            sheet_summary.write_number_with_format(r, 3, dept.scheduled_count as f64, &num_fmt)?;
            sheet_summary.write_number_with_format(r, 4, dept.walk_in_count as f64, &num_fmt)?;
            sheet_summary.write_number_with_format(r, 5, dept.total_actual_guests as f64, &num_fmt)?;
        }
        r += 1;
    }

    if include_visitor_details {
        let sheet_book = workbook.add_worksheet();
        sheet_book.set_name("Buku Tamu")?;
        sheet_book.set_freeze_panes(1, 0)?;

        let headers = [
            ("Kode Kunjungan", 20.0),
            ("Tanggal", 14.0),
            ("Jam Jadwal", 16.0),
            ("Jenis", 16.0),
            ("Tipe Tamu", 14.0),
            ("Status", 22.0),
            ("Unit Kerja", 26.0),
            ("Lokasi", 20.0),
            ("Tuan Rumah", 24.0),
            ("Nama Tamu", 26.0),
            ("Asal Instansi", 26.0),
            ("Telepon (Masked)", 18.0),
            ("Jenis ID", 14.0),
            ("No. Identitas (Masked)", 22.0),
            ("Jml Rencana", 12.0),
            ("Jml Aktual", 12.0),
            ("Keperluan", 20.0),
            ("Kartu Tamu", 14.0),
            ("Check-in", 18.0),
            ("Check-out", 18.0),
            ("Anonimisasi", 14.0),
        ];

        for (col_idx, (title, width)) in headers.iter().enumerate() {
            let c = u16::try_from(col_idx).unwrap_or(0);
            sheet_book.set_column_width(c, *width)?;
            sheet_book.write_string_with_format(0, c, *title, &header_fmt)?;
        }

        for (idx, row) in rows.iter().enumerate() {
            let r = u32::try_from(idx + 1).unwrap_or(u32::MAX);
            sheet_book.write_string_with_format(r, 0, sanitize_spreadsheet_text(&row.visit_code), &cell_fmt)?;
            sheet_book.write_string_with_format(r, 1, format_visit_date_cell(row, tz), &cell_fmt)?;
            sheet_book.write_string_with_format(r, 2, format_schedule_window_cell(row, tz), &cell_fmt)?;
            sheet_book.write_string_with_format(r, 3, kind_label(row.visit_kind), &cell_fmt)?;
            sheet_book.write_string_with_format(r, 4, party_label(row.party_type), &cell_fmt)?;
            sheet_book.write_string_with_format(r, 5, status_label(row.status), &cell_fmt)?;
            sheet_book.write_string_with_format(r, 6, sanitize_spreadsheet_text(&row.department_name), &cell_fmt)?;
            sheet_book.write_string_with_format(
                r,
                7,
                sanitize_spreadsheet_text(row.location_name.as_deref().unwrap_or("-")),
                &cell_fmt,
            )?;
            sheet_book.write_string_with_format(
                r,
                8,
                sanitize_spreadsheet_text(row.host_name.as_deref().unwrap_or("-")),
                &cell_fmt,
            )?;
            sheet_book.write_string_with_format(r, 9, sanitize_spreadsheet_text(&row.visitor_name), &cell_fmt)?;
            sheet_book.write_string_with_format(
                r,
                10,
                sanitize_spreadsheet_text(row.visitor_origin.as_deref().unwrap_or("-")),
                &cell_fmt,
            )?;
            sheet_book.write_string_with_format(
                r,
                11,
                row.visitor_phone_masked.as_deref().unwrap_or("-"),
                &cell_fmt,
            )?;
            sheet_book.write_string_with_format(r, 12, doc_type_label(row.id_doc_type), &cell_fmt)?;
            sheet_book.write_string_with_format(
                r,
                13,
                row.id_doc_number_masked.as_deref().unwrap_or("-"),
                &cell_fmt,
            )?;
            sheet_book.write_number_with_format(r, 14, f64::from(row.planned_guest_count), &num_fmt)?;
            if let Some(actual) = row.actual_guest_count {
                sheet_book.write_number_with_format(r, 15, f64::from(actual), &num_fmt)?;
            } else {
                sheet_book.write_string_with_format(r, 15, "-", &cell_fmt)?;
            }
            sheet_book.write_string_with_format(r, 16, sanitize_spreadsheet_text(&row.purpose_category), &cell_fmt)?;
            sheet_book.write_string_with_format(
                r,
                17,
                sanitize_spreadsheet_text(row.visitor_badge_number.as_deref().unwrap_or("-")),
                &cell_fmt,
            )?;
            sheet_book.write_string_with_format(
                r,
                18,
                row.checked_in_at
                    .map_or_else(|| "-".to_owned(), |ts| format_ts_datetime(ts, tz)),
                &cell_fmt,
            )?;
            sheet_book.write_string_with_format(
                r,
                19,
                row.checked_out_at
                    .map_or_else(|| "-".to_owned(), |ts| format_ts_datetime(ts, tz)),
                &cell_fmt,
            )?;
            sheet_book.write_string_with_format(
                r,
                20,
                if row.anonymized_at.is_some() {
                    "Teranonimkan"
                } else {
                    "Aktif"
                },
                &cell_fmt,
            )?;
        }
    }

    Ok(workbook.save_to_buffer()?)
}

enum DecodedPdfLogo {
    Png {
        width: i32,
        height: i32,
        color_space: &'static [u8],
        pixels: Vec<u8>,
        alpha: Option<Vec<u8>>,
    },
    Jpeg {
        width: i32,
        height: i32,
        color_space: &'static [u8],
        raw_bytes: Vec<u8>,
    },
}

fn parse_jpeg_dimensions(bytes: &[u8]) -> Option<(i32, i32, u8)> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut i = 2usize;
    while i + 3 < bytes.len() {
        if bytes[i] != 0xFF {
            i += 1;
            continue;
        }
        while i < bytes.len() && bytes[i] == 0xFF {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let marker = bytes[i];
        i += 1;
        if matches!(marker, 0xD8 | 0xD9 | 0x01 | 0xD0..=0xD7) {
            continue;
        }
        if i + 1 >= bytes.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > bytes.len() {
            break;
        }
        if matches!(marker, 0xC0..=0xC2) && seg_len >= 8 {
            let height = i32::from(u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]));
            let width = i32::from(u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]));
            let components = bytes[i + 7];
            if width > 0 && height > 0 {
                return Some((width, height, components));
            }
        }
        i += seg_len;
    }
    None
}

async fn load_agency_logo_for_pdf(agency: &Agency) -> Option<DecodedPdfLogo> {
    let key = agency.logo_object_key.as_deref()?.trim();
    if key.is_empty() {
        return None;
    }

    let disk = match storage::disk() {
        Ok(disk) => disk,
        Err(err) => {
            tracing::warn!(agency_id = %agency.id, %err, "Gagal membuka disk S3 saat memuat logo kop PDF");
            return None;
        }
    };

    let bytes = match disk.get(key).await {
        Ok(bytes) => bytes,
        Err(err) => {
            tracing::warn!(agency_id = %agency.id, key, %err, "Logo OPD tidak dapat dimuat dari S3 untuk PDF");
            return None;
        }
    };

    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        let mut decoder = png::Decoder::new(Cursor::new(bytes.as_ref()));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let Ok(mut reader) = decoder.read_info() else {
            return None;
        };
        let mut buf = vec![0u8; reader.output_buffer_size()];
        let Ok(info) = reader.next_frame(&mut buf) else {
            return None;
        };
        let raw = &buf[..info.buffer_size()];
        let w = i32::try_from(info.width).ok()?;
        let h = i32::try_from(info.height).ok()?;
        if w <= 0 || h <= 0 {
            return None;
        }

        return match info.color_type {
            png::ColorType::Rgb => Some(DecodedPdfLogo::Png {
                width: w,
                height: h,
                color_space: b"DeviceRGB",
                pixels: raw.to_vec(),
                alpha: None,
            }),
            png::ColorType::Rgba => {
                let (chunks, _) = raw.as_chunks::<4>();
                let mut rgb = Vec::with_capacity(chunks.len() * 3);
                let mut alpha = Vec::with_capacity(chunks.len());
                for px in chunks {
                    rgb.extend_from_slice(&px[..3]);
                    alpha.push(px[3]);
                }
                Some(DecodedPdfLogo::Png {
                    width: w,
                    height: h,
                    color_space: b"DeviceRGB",
                    pixels: rgb,
                    alpha: Some(alpha),
                })
            }
            png::ColorType::Grayscale => Some(DecodedPdfLogo::Png {
                width: w,
                height: h,
                color_space: b"DeviceGray",
                pixels: raw.to_vec(),
                alpha: None,
            }),
            png::ColorType::GrayscaleAlpha => {
                let (chunks, _) = raw.as_chunks::<2>();
                let mut gray = Vec::with_capacity(chunks.len());
                let mut alpha = Vec::with_capacity(chunks.len());
                for px in chunks {
                    gray.push(px[0]);
                    alpha.push(px[1]);
                }
                Some(DecodedPdfLogo::Png {
                    width: w,
                    height: h,
                    color_space: b"DeviceGray",
                    pixels: gray,
                    alpha: Some(alpha),
                })
            }
            png::ColorType::Indexed => None,
        };
    }

    if let Some((width, height, components)) = parse_jpeg_dimensions(bytes.as_ref()) {
        let color_space: &'static [u8] = if components == 1 { b"DeviceGray" } else { b"DeviceRGB" };
        return Some(DecodedPdfLogo::Jpeg {
            width,
            height,
            color_space,
            raw_bytes: bytes.to_vec(),
        });
    }

    None
}

fn to_winansi_bytes(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for ch in text.chars() {
        let byte = match ch {
            '\u{0020}'..='\u{007E}' => ch as u8,
            '\u{00A0}'..='\u{00FF}' => ch as u8,
            '–' | '—' | '−' => b'-',
            '‘' | '’' => b'\'',
            '“' | '”' => b'"',
            '•' => 0x95,
            '…' => b'.',
            '\n' | '\r' | '\t' => b' ',
            _ => b'?',
        };
        out.push(byte);
    }
    out
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_owned();
    }
    if max_chars <= 3 {
        return text.chars().take(max_chars).collect();
    }
    let prefix: String = text.chars().take(max_chars - 3).collect();
    format!("{prefix}...")
}

fn pdf_draw_text(content: &mut Content, font_key: &[u8], size: f32, x: f32, y: f32, rgb: (f32, f32, f32), text: &str) {
    let encoded = to_winansi_bytes(text);
    content
        .begin_text()
        .set_font(Name(font_key), size)
        .set_fill_rgb(rgb.0, rgb.1, rgb.2)
        .next_line(x, y)
        .show(Str(&encoded))
        .end_text();
}

fn pdf_draw_filled_rect(content: &mut Content, x: f32, y: f32, w: f32, h: f32, rgb: (f32, f32, f32)) {
    content
        .save_state()
        .set_fill_rgb(rgb.0, rgb.1, rgb.2)
        .rect(x, y, w, h)
        .fill_nonzero()
        .restore_state();
}

fn pdf_draw_line(content: &mut Content, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, rgb: (f32, f32, f32)) {
    content
        .save_state()
        .set_stroke_rgb(rgb.0, rgb.1, rgb.2)
        .set_line_width(width)
        .move_to(x1, y1)
        .line_to(x2, y2)
        .stroke()
        .restore_state();
}

async fn render_pdf(
    agency: &Agency,
    summary: &AgencyReportSummary,
    rows: &[ExportVisitRow],
    include_visitor_details: bool,
) -> laravel::Result<Vec<u8>> {
    // A4 Landscape in points: 842 x 595 pt
    const PAGE_W: f32 = 842.0;
    const PAGE_H: f32 = 595.0;
    const MARGIN: f32 = 34.0;
    const CONTENT_W: f32 = PAGE_W - (2.0 * MARGIN);
    const FOOTER_Y: f32 = 24.0;
    const MIN_Y: f32 = 46.0;

    let letterhead = extract_letterhead(agency);
    let tz = summary.period.timezone.as_str();
    let logo = load_agency_logo_for_pdf(agency).await;
    let printed_at = format_ts_datetime(laravel::now().timestamp(), tz);

    let mut pdf = Pdf::new();
    let mut next_id = 1i32;
    let mut alloc = || {
        let id = Ref::new(next_id);
        next_id += 1;
        id
    };

    let catalog_id = alloc();
    let pages_id = alloc();
    let font_regular_id = alloc();
    let font_bold_id = alloc();

    pdf.catalog(catalog_id).pages(pages_id);
    pdf.type1_font(font_regular_id)
        .base_font(Name(b"Helvetica"))
        .encoding_predefined(Name(b"WinAnsiEncoding"));
    pdf.type1_font(font_bold_id)
        .base_font(Name(b"Helvetica-Bold"))
        .encoding_predefined(Name(b"WinAnsiEncoding"));

    let logo_info = logo.as_ref().map(|img| {
        let img_id = alloc();
        match img {
            DecodedPdfLogo::Png {
                width,
                height,
                color_space,
                pixels,
                alpha,
            } => {
                let smask_id = alpha.as_ref().map(|_| alloc());
                if let (Some(mask_ref), Some(alpha_bytes)) = (smask_id, alpha) {
                    let mut mask = pdf.image_xobject(mask_ref, alpha_bytes);
                    mask.width(*width)
                        .height(*height)
                        .color_space_name(Name(b"DeviceGray"))
                        .bits_per_component(8);
                    mask.finish();
                }
                let mut xobj = pdf.image_xobject(img_id, pixels);
                xobj.width(*width)
                    .height(*height)
                    .color_space_name(Name(color_space))
                    .bits_per_component(8);
                if let Some(mask_ref) = smask_id {
                    xobj.s_mask(mask_ref);
                }
                xobj.finish();
                (img_id, *width as f32, *height as f32)
            }
            DecodedPdfLogo::Jpeg {
                width,
                height,
                color_space,
                raw_bytes,
            } => {
                let mut xobj = pdf.image_xobject(img_id, raw_bytes);
                xobj.width(*width)
                    .height(*height)
                    .color_space_name(Name(color_space))
                    .bits_per_component(8)
                    .filter(Filter::DctDecode);
                xobj.finish();
                (img_id, *width as f32, *height as f32)
            }
        }
    });

    let mut pages_content: Vec<(Content, bool)> = Vec::new();

    // Start Page 1 with Kop Surat OPD
    let mut current = Content::new();
    let mut y = PAGE_H - MARGIN;

    let mut header_x = MARGIN;
    if let Some((_, iw, ih)) = logo_info {
        let max_dim = 48.0;
        let scale = (max_dim / iw).min(max_dim / ih).min(1.0);
        let draw_w = iw * scale;
        let draw_h = ih * scale;
        current
            .save_state()
            .transform([draw_w, 0.0, 0.0, draw_h, MARGIN, y - draw_h])
            .x_object(Name(b"Logo"))
            .restore_state();
        header_x = MARGIN + draw_w + 12.0;
    }

    pdf_draw_text(
        &mut current,
        b"F2",
        10.5,
        header_x,
        y - 12.0,
        (0.15, 0.22, 0.35),
        &letterhead.line_1,
    );
    pdf_draw_text(
        &mut current,
        b"F2",
        13.5,
        header_x,
        y - 27.0,
        (0.06, 0.09, 0.16),
        &letterhead.line_2,
    );
    if !letterhead.address.is_empty() {
        pdf_draw_text(
            &mut current,
            b"F1",
            8.5,
            header_x,
            y - 39.0,
            (0.28, 0.33, 0.41),
            &letterhead.address,
        );
    }
    if !letterhead.contact.is_empty() {
        pdf_draw_text(
            &mut current,
            b"F1",
            8.0,
            header_x,
            y - 49.0,
            (0.39, 0.45, 0.55),
            &letterhead.contact,
        );
    }

    y -= 56.0;
    pdf_draw_line(&mut current, MARGIN, y, PAGE_W - MARGIN, y, 1.8, (0.06, 0.09, 0.16));
    pdf_draw_line(
        &mut current,
        MARGIN,
        y - 3.0,
        PAGE_W - MARGIN,
        y - 3.0,
        0.6,
        (0.06, 0.09, 0.16),
    );
    y -= 20.0;

    let doc_title = if include_visitor_details {
        "LAPORAN REKAPITULASI & BUKU TAMU KUNJUNGAN"
    } else {
        "LAPORAN REKAPITULASI KUNJUNGAN (AGREGAT PIMPINAN)"
    };
    pdf_draw_text(&mut current, b"F2", 12.0, MARGIN, y, (0.06, 0.09, 0.16), doc_title);
    y -= 14.0;
    let meta_line = format!(
        "OPD: {} ({})  |  Periode: {}  |  Dicetak: {printed_at} ({tz})",
        agency.name,
        agency.short_name,
        period_label(summary)
    );
    pdf_draw_text(&mut current, b"F1", 8.5, MARGIN, y, (0.28, 0.33, 0.41), &meta_line);
    y -= 16.0;

    // KPI strip
    pdf_draw_filled_rect(&mut current, MARGIN, y - 28.0, CONTENT_W, 28.0, (0.95, 0.96, 0.98));
    let kpi_line = format!(
        "Total: {}   |   Terjadwal: {}   |   Walk-in: {}   |   Tamu Hadir Aktual: {}   |   Belum Lapor Pulang: {}   |   Persetujuan: {:.1}%",
        summary.totals.total_visits,
        summary.totals.scheduled_count,
        summary.totals.walk_in_count,
        summary.totals.total_actual_guests,
        summary.totals.auto_closed_unreported_count,
        summary.totals.approval_rate_percent
    );
    pdf_draw_text(
        &mut current,
        b"F2",
        9.0,
        MARGIN + 8.0,
        y - 17.0,
        (0.12, 0.23, 0.54),
        &kpi_line,
    );
    y -= 42.0;

    if include_visitor_details {
        let cols: [(&str, f32, usize); 8] = [
            ("No", 24.0, 4),
            ("Kode & Tanggal", 118.0, 22),
            ("Nama Tamu & Instansi", 168.0, 32),
            ("Kontak / ID (Masked)", 122.0, 23),
            ("Jenis / Jml", 82.0, 15),
            ("Unit Kerja & Tuan Rumah", 126.0, 24),
            ("Keperluan", 72.0, 14),
            ("Status", 62.0, 14),
        ];

        let draw_table_header = |content: &mut Content, top_y: f32| -> f32 {
            pdf_draw_filled_rect(content, MARGIN, top_y - 20.0, CONTENT_W, 20.0, (0.12, 0.23, 0.54));
            let mut cx = MARGIN + 4.0;
            for (title, w, _) in &cols {
                pdf_draw_text(content, b"F2", 7.8, cx, top_y - 13.0, (1.0, 1.0, 1.0), title);
                cx += *w;
            }
            top_y - 20.0
        };

        y = draw_table_header(&mut current, y);

        if rows.is_empty() {
            pdf_draw_text(
                &mut current,
                b"F1",
                9.0,
                MARGIN + 8.0,
                y - 18.0,
                (0.39, 0.45, 0.55),
                "Tidak ada data kunjungan pada periode dan filter yang dipilih.",
            );
        } else {
            for (idx, row) in rows.iter().enumerate() {
                const ROW_H: f32 = 24.0;
                if y - ROW_H < MIN_Y {
                    pages_content.push((current, true));
                    current = Content::new();
                    y = PAGE_H - MARGIN;
                    pdf_draw_text(
                        &mut current,
                        b"F2",
                        9.5,
                        MARGIN,
                        y - 10.0,
                        (0.06, 0.09, 0.16),
                        &format!("{} — Lanjutan Buku Tamu ({})", agency.short_name, period_label(summary)),
                    );
                    y -= 20.0;
                    y = draw_table_header(&mut current, y);
                }

                if idx % 2 == 1 {
                    pdf_draw_filled_rect(&mut current, MARGIN, y - ROW_H, CONTENT_W, ROW_H, (0.97, 0.98, 0.99));
                }
                pdf_draw_line(
                    &mut current,
                    MARGIN,
                    y - ROW_H,
                    PAGE_W - MARGIN,
                    y - ROW_H,
                    0.4,
                    (0.85, 0.88, 0.92),
                );

                let date_str = format_visit_date_cell(row, tz);
                let phone_line = truncate_chars(row.visitor_phone_masked.as_deref().unwrap_or("-"), cols[3].2);
                let doc_line = truncate_chars(row.id_doc_number_masked.as_deref().unwrap_or("-"), cols[3].2);
                let count_str = format!(
                    "{} ({})",
                    kind_label(row.visit_kind),
                    row.actual_guest_count.unwrap_or(row.planned_guest_count)
                );
                let unit_host = format!("{} / {}", row.department_name, row.host_name.as_deref().unwrap_or("-"));
                let visitor_line1 = truncate_chars(&row.visitor_name, cols[2].2);
                let visitor_line2 = truncate_chars(row.visitor_origin.as_deref().unwrap_or("-"), cols[2].2);

                let mut cx = MARGIN + 4.0;
                pdf_draw_text(
                    &mut current,
                    b"F1",
                    7.6,
                    cx,
                    y - 10.0,
                    (0.06, 0.09, 0.16),
                    &(idx + 1).to_string(),
                );
                cx += cols[0].1;

                pdf_draw_text(
                    &mut current,
                    b"F2",
                    7.4,
                    cx,
                    y - 10.0,
                    (0.06, 0.09, 0.16),
                    &truncate_chars(&row.visit_code, cols[1].2),
                );
                pdf_draw_text(&mut current, b"F1", 7.0, cx, y - 19.0, (0.39, 0.45, 0.55), &date_str);
                cx += cols[1].1;

                pdf_draw_text(
                    &mut current,
                    b"F2",
                    7.5,
                    cx,
                    y - 10.0,
                    (0.06, 0.09, 0.16),
                    &visitor_line1,
                );
                pdf_draw_text(
                    &mut current,
                    b"F1",
                    7.0,
                    cx,
                    y - 19.0,
                    (0.39, 0.45, 0.55),
                    &visitor_line2,
                );
                cx += cols[2].1;

                pdf_draw_text(&mut current, b"F1", 7.2, cx, y - 10.0, (0.06, 0.09, 0.16), &phone_line);
                pdf_draw_text(&mut current, b"F1", 7.0, cx, y - 19.0, (0.39, 0.45, 0.55), &doc_line);
                cx += cols[3].1;

                pdf_draw_text(
                    &mut current,
                    b"F1",
                    7.2,
                    cx,
                    y - 11.0,
                    (0.06, 0.09, 0.16),
                    &truncate_chars(&count_str, cols[4].2),
                );
                cx += cols[4].1;

                pdf_draw_text(
                    &mut current,
                    b"F1",
                    7.2,
                    cx,
                    y - 11.0,
                    (0.06, 0.09, 0.16),
                    &truncate_chars(&unit_host, cols[5].2),
                );
                cx += cols[5].1;

                pdf_draw_text(
                    &mut current,
                    b"F1",
                    7.2,
                    cx,
                    y - 11.0,
                    (0.06, 0.09, 0.16),
                    &truncate_chars(&row.purpose_category, cols[6].2),
                );
                cx += cols[6].1;

                pdf_draw_text(
                    &mut current,
                    b"F1",
                    7.2,
                    cx,
                    y - 11.0,
                    (0.06, 0.09, 0.16),
                    &truncate_chars(status_label(row.status), cols[7].2),
                );

                y -= ROW_H;
            }
        }
    } else {
        // Executive aggregate summary table (strictly zero individual PII)
        pdf_draw_filled_rect(&mut current, MARGIN, y - 20.0, CONTENT_W, 20.0, (0.12, 0.23, 0.54));
        pdf_draw_text(
            &mut current,
            b"F2",
            8.2,
            MARGIN + 6.0,
            y - 13.0,
            (1.0, 1.0, 1.0),
            "Unit Kerja",
        );
        pdf_draw_text(
            &mut current,
            b"F2",
            8.2,
            MARGIN + 260.0,
            y - 13.0,
            (1.0, 1.0, 1.0),
            "Kode",
        );
        pdf_draw_text(
            &mut current,
            b"F2",
            8.2,
            MARGIN + 350.0,
            y - 13.0,
            (1.0, 1.0, 1.0),
            "Total Kunjungan",
        );
        pdf_draw_text(
            &mut current,
            b"F2",
            8.2,
            MARGIN + 460.0,
            y - 13.0,
            (1.0, 1.0, 1.0),
            "Terjadwal",
        );
        pdf_draw_text(
            &mut current,
            b"F2",
            8.2,
            MARGIN + 550.0,
            y - 13.0,
            (1.0, 1.0, 1.0),
            "Walk-in",
        );
        pdf_draw_text(
            &mut current,
            b"F2",
            8.2,
            MARGIN + 640.0,
            y - 13.0,
            (1.0, 1.0, 1.0),
            "Tamu Aktual",
        );
        y -= 20.0;

        for (idx, dept) in summary.by_department.iter().enumerate() {
            const ROW_H: f32 = 20.0;
            if y - ROW_H < MIN_Y {
                pages_content.push((current, true));
                current = Content::new();
                y = PAGE_H - MARGIN - 20.0;
            }
            if idx % 2 == 1 {
                pdf_draw_filled_rect(&mut current, MARGIN, y - ROW_H, CONTENT_W, ROW_H, (0.97, 0.98, 0.99));
            }
            pdf_draw_text(
                &mut current,
                b"F1",
                8.2,
                MARGIN + 6.0,
                y - 13.0,
                (0.06, 0.09, 0.16),
                &truncate_chars(&dept.department_name, 42),
            );
            pdf_draw_text(
                &mut current,
                b"F1",
                8.2,
                MARGIN + 260.0,
                y - 13.0,
                (0.06, 0.09, 0.16),
                &dept.department_code,
            );
            pdf_draw_text(
                &mut current,
                b"F1",
                8.2,
                MARGIN + 350.0,
                y - 13.0,
                (0.06, 0.09, 0.16),
                &dept.total_visits.to_string(),
            );
            pdf_draw_text(
                &mut current,
                b"F1",
                8.2,
                MARGIN + 460.0,
                y - 13.0,
                (0.06, 0.09, 0.16),
                &dept.scheduled_count.to_string(),
            );
            pdf_draw_text(
                &mut current,
                b"F1",
                8.2,
                MARGIN + 550.0,
                y - 13.0,
                (0.06, 0.09, 0.16),
                &dept.walk_in_count.to_string(),
            );
            pdf_draw_text(
                &mut current,
                b"F1",
                8.2,
                MARGIN + 640.0,
                y - 13.0,
                (0.06, 0.09, 0.16),
                &dept.total_actual_guests.to_string(),
            );
            y -= ROW_H;
        }
    }

    pages_content.push((current, false));

    let total_pages = pages_content.len();
    let mut page_ids = Vec::with_capacity(total_pages);

    for (idx, (mut content, _)) in pages_content.into_iter().enumerate() {
        pdf_draw_line(
            &mut content,
            MARGIN,
            FOOTER_Y + 12.0,
            PAGE_W - MARGIN,
            FOOTER_Y + 12.0,
            0.5,
            (0.8, 0.84, 0.89),
        );
        pdf_draw_text(
            &mut content,
            b"F1",
            7.2,
            MARGIN,
            FOOTER_Y,
            (0.39, 0.45, 0.55),
            &letterhead.footer_note,
        );
        pdf_draw_text(
            &mut content,
            b"F1",
            7.2,
            PAGE_W - MARGIN - 72.0,
            FOOTER_Y,
            (0.39, 0.45, 0.55),
            &format!("Halaman {} dari {total_pages}", idx + 1),
        );

        let page_id = alloc();
        let content_id = alloc();
        page_ids.push(page_id);

        let buf = content.finish();
        pdf.stream(content_id, &buf);

        let mut page = pdf.page(page_id);
        page.media_box(Rect::new(0.0, 0.0, PAGE_W, PAGE_H));
        page.parent(pages_id);
        page.contents(content_id);
        let mut resources = page.resources();
        let mut fonts = resources.fonts();
        fonts.pair(Name(b"F1"), font_regular_id);
        fonts.pair(Name(b"F2"), font_bold_id);
        fonts.finish();
        if idx == 0
            && let Some((img_id, _, _)) = logo_info
        {
            resources.x_objects().pair(Name(b"Logo"), img_id);
        }
        resources.finish();
        page.finish();
    }

    pdf.pages(pages_id)
        .kids(page_ids)
        .count(i32::try_from(total_pages).unwrap_or(1));

    Ok(pdf.finish())
}

fn select_ikm_sums(query: db::Builder) -> db::Builder {
    query.select([
        db::raw!("count(*)::bigint").alias("respondent_count"),
        db::raw!("coalesce(sum(vs.u1_persyaratan), 0)::bigint").alias("s1"),
        db::raw!("coalesce(sum(vs.u2_prosedur), 0)::bigint").alias("s2"),
        db::raw!("coalesce(sum(vs.u3_waktu), 0)::bigint").alias("s3"),
        db::raw!("coalesce(sum(vs.u4_biaya), 0)::bigint").alias("s4"),
        db::raw!("coalesce(sum(vs.u5_produk), 0)::bigint").alias("s5"),
        db::raw!("coalesce(sum(vs.u6_kompetensi), 0)::bigint").alias("s6"),
        db::raw!("coalesce(sum(vs.u7_perilaku), 0)::bigint").alias("s7"),
        db::raw!("coalesce(sum(vs.u8_pengaduan), 0)::bigint").alias("s8"),
        db::raw!("coalesce(sum(vs.u9_sarana), 0)::bigint").alias("s9"),
    ])
}

fn apply_survey_agency_filters(
    query: db::Builder,
    agency_id: Option<Uuid>,
    department_id: Option<Uuid>,
    start_ts: Option<Timestamp>,
    end_ts: Option<Timestamp>,
) -> db::Builder {
    query
        .when_some(agency_id, |q, id| q.filter(col("vs.agency_id").eq(id)))
        .when_some(department_id, |q, id| q.filter(col("vs.department_id").eq(id)))
        .when_some(start_ts, |q, ts| q.filter(col("vs.submitted_at").ge(ts)))
        .when_some(end_ts, |q, ts| q.filter(col("vs.submitted_at").lt(ts)))
}

pub async fn build_agency_ikm_report(
    agency: &Agency,
    filters: &AgencyReportFilters,
) -> laravel::Result<AgencyIkmReport> {
    let timezone = resolve_timezone(&agency.operating_hours_json);
    let (start_ts, end_ts) = validate_and_resolve_range(filters.from, filters.to, &timezone)?;

    let sums_row: IkmSumsRow = select_ikm_sums(apply_survey_agency_filters(
        db::table("visit_surveys as vs"),
        Some(agency.id),
        filters.department_id,
        start_ts,
        end_ts,
    ))
    .first()
    .await?
    .unwrap_or_default();

    let eligible_visit_count: i64 = db::table("visits as v")
        .filter(col("v.agency_id").eq(agency.id))
        .filter(db::raw!("v.status in ('checked_out', 'auto_closed_unreported')"))
        .when_some(filters.department_id, |q, dept_id| {
            q.filter(col("v.department_id").eq(dept_id))
        })
        .when_some(start_ts, |q, ts| {
            q.filter(db::raw!(
                "coalesce(v.checked_out_at, v.updated_at, v.created_at) >= {ts}"
            ))
        })
        .when_some(end_ts, |q, ts| {
            q.filter(db::raw!(
                "coalesce(v.checked_out_at, v.updated_at, v.created_at) < {ts}"
            ))
        })
        .select([db::raw!("count(*)::bigint").alias("eligible_count")])
        .first::<EligibleCountRow>()
        .await?
        .map_or(0, |r| r.eligible_count);

    let dept_rows: Vec<IkmGroupSumsRow> = apply_survey_agency_filters(
        db::table("visit_surveys as vs"),
        Some(agency.id),
        filters.department_id,
        start_ts,
        end_ts,
    )
    .join("departments as d", col("d.id").eq(col("vs.department_id")))
    .select([
        col("vs.department_id").alias("group_id"),
        col("d.name").alias("group_name"),
        col("d.code").alias("group_code"),
        db::raw!("count(*)::bigint").alias("respondent_count"),
        db::raw!("coalesce(sum(vs.u1_persyaratan), 0)::bigint").alias("s1"),
        db::raw!("coalesce(sum(vs.u2_prosedur), 0)::bigint").alias("s2"),
        db::raw!("coalesce(sum(vs.u3_waktu), 0)::bigint").alias("s3"),
        db::raw!("coalesce(sum(vs.u4_biaya), 0)::bigint").alias("s4"),
        db::raw!("coalesce(sum(vs.u5_produk), 0)::bigint").alias("s5"),
        db::raw!("coalesce(sum(vs.u6_kompetensi), 0)::bigint").alias("s6"),
        db::raw!("coalesce(sum(vs.u7_perilaku), 0)::bigint").alias("s7"),
        db::raw!("coalesce(sum(vs.u8_pengaduan), 0)::bigint").alias("s8"),
        db::raw!("coalesce(sum(vs.u9_sarana), 0)::bigint").alias("s9"),
    ])
    .group_by(["vs.department_id", "d.name", "d.code"])
    .order_by(db::raw!("count(*)").desc())
    .order_by("d.name")
    .get()
    .await?;

    let feedbacks: Vec<IkmFeedbackRow> = apply_survey_agency_filters(
        db::table("visit_surveys as vs"),
        Some(agency.id),
        filters.department_id,
        start_ts,
        end_ts,
    )
    .join("departments as d", col("d.id").eq(col("vs.department_id")))
    .filter(db::raw!(
        "vs.feedback_comment is not null and btrim(vs.feedback_comment) <> ''"
    ))
    .select([
        col("d.name").alias("department_name"),
        col("vs.ikm_value").alias("ikm_value"),
        col("vs.service_grade").alias("service_grade"),
        col("vs.feedback_comment").alias("feedback_comment"),
        col("vs.submitted_channel").alias("submitted_channel"),
        col("vs.submitted_at").alias("submitted_at"),
    ])
    .order_by(col("vs.submitted_at").desc())
    .limit(20)
    .get()
    .await?;

    let agg = aggregate_ikm_from_sums(sums_row.respondent_count, sums_row.sums_array());
    let by_department = dept_rows
        .into_iter()
        .map(|r| {
            let sub = aggregate_ikm_from_sums(
                r.respondent_count,
                [r.s1, r.s2, r.s3, r.s4, r.s5, r.s6, r.s7, r.s8, r.s9],
            );
            DepartmentIkmItem {
                department_id: r.group_id,
                department_name: r.group_name,
                department_code: r.group_code,
                respondent_count: sub.respondent_count,
                ikm_value: sub.ikm_value,
                service_grade: sub.service_grade,
                service_label: sub.service_label,
            }
        })
        .collect();

    Ok(AgencyIkmReport {
        agency: ReportAgencyHeader {
            id: agency.id,
            slug: agency.slug.clone(),
            name: agency.name.clone(),
            short_name: agency.short_name.clone(),
        },
        period: ReportPeriod {
            from: filters.from,
            to: filters.to,
            timezone,
        },
        respondent_count: agg.respondent_count,
        eligible_visit_count,
        response_rate_percent: round_percent(agg.respondent_count, eligible_visit_count),
        nrr_weighted: agg.nrr_weighted,
        ikm_value: agg.ikm_value,
        service_grade: agg.service_grade,
        service_label: agg.service_label,
        elements: agg.elements,
        by_department,
        recent_feedbacks: feedbacks
            .into_iter()
            .map(|f| IkmFeedbackItem {
                department_name: f.department_name,
                ikm_value: f.ikm_value,
                service_grade: f.service_grade,
                feedback_comment: f.feedback_comment,
                submitted_channel: f.submitted_channel,
                submitted_at: f.submitted_at,
            })
            .collect(),
    })
}

pub async fn build_parent_ikm_report(filters: &ParentReportFilters) -> laravel::Result<ParentIkmReport> {
    let timezone = "Asia/Jakarta".to_owned();
    let (start_ts, end_ts) = validate_and_resolve_range(filters.from, filters.to, &timezone)?;

    let agencies: Vec<AgencyMetaRow> = db::table("agencies")
        .select(["id", "slug", "name", "short_name", "is_active"])
        .when_some(filters.agency_id, |q, id| q.filter(col("id").eq(id)))
        .order_by("name")
        .get()
        .await?;

    let sums_row: IkmSumsRow = select_ikm_sums(apply_survey_agency_filters(
        db::table("visit_surveys as vs"),
        filters.agency_id,
        None,
        start_ts,
        end_ts,
    ))
    .first()
    .await?
    .unwrap_or_default();

    let eligible_rows: Vec<AgencyEligibleCountRow> = db::table("visits as v")
        .when_some(filters.agency_id, |q, id| q.filter(col("v.agency_id").eq(id)))
        .filter(db::raw!("v.status in ('checked_out', 'auto_closed_unreported')"))
        .when_some(start_ts, |q, ts| {
            q.filter(db::raw!(
                "coalesce(v.checked_out_at, v.updated_at, v.created_at) >= {ts}"
            ))
        })
        .when_some(end_ts, |q, ts| {
            q.filter(db::raw!(
                "coalesce(v.checked_out_at, v.updated_at, v.created_at) < {ts}"
            ))
        })
        .select([
            col("v.agency_id").alias("agency_id"),
            db::raw!("count(*)::bigint").alias("eligible_count"),
        ])
        .group_by(["v.agency_id"])
        .get()
        .await?;

    let eligible_map: BTreeMap<Uuid, i64> = eligible_rows
        .into_iter()
        .map(|r| (r.agency_id, r.eligible_count))
        .collect();
    let total_eligible: i64 = eligible_map.values().sum();

    let per_agency_rows: Vec<IkmGroupSumsRow> = apply_survey_agency_filters(
        db::table("visit_surveys as vs"),
        filters.agency_id,
        None,
        start_ts,
        end_ts,
    )
    .join("agencies as a", col("a.id").eq(col("vs.agency_id")))
    .select([
        col("vs.agency_id").alias("group_id"),
        col("a.name").alias("group_name"),
        col("a.short_name").alias("group_code"),
        db::raw!("count(*)::bigint").alias("respondent_count"),
        db::raw!("coalesce(sum(vs.u1_persyaratan), 0)::bigint").alias("s1"),
        db::raw!("coalesce(sum(vs.u2_prosedur), 0)::bigint").alias("s2"),
        db::raw!("coalesce(sum(vs.u3_waktu), 0)::bigint").alias("s3"),
        db::raw!("coalesce(sum(vs.u4_biaya), 0)::bigint").alias("s4"),
        db::raw!("coalesce(sum(vs.u5_produk), 0)::bigint").alias("s5"),
        db::raw!("coalesce(sum(vs.u6_kompetensi), 0)::bigint").alias("s6"),
        db::raw!("coalesce(sum(vs.u7_perilaku), 0)::bigint").alias("s7"),
        db::raw!("coalesce(sum(vs.u8_pengaduan), 0)::bigint").alias("s8"),
        db::raw!("coalesce(sum(vs.u9_sarana), 0)::bigint").alias("s9"),
    ])
    .group_by(["vs.agency_id", "a.name", "a.short_name"])
    .get()
    .await?;

    let mut per_agency_map: BTreeMap<Uuid, IkmGroupSumsRow> =
        per_agency_rows.into_iter().map(|r| (r.group_id, r)).collect();

    let mut by_agency: Vec<AgencyIkmOverviewItem> = agencies
        .into_iter()
        .map(|ag| {
            let eligible = eligible_map.get(&ag.id).copied().unwrap_or(0);
            if let Some(row) = per_agency_map.remove(&ag.id) {
                let sub = aggregate_ikm_from_sums(
                    row.respondent_count,
                    [row.s1, row.s2, row.s3, row.s4, row.s5, row.s6, row.s7, row.s8, row.s9],
                );
                AgencyIkmOverviewItem {
                    agency_id: ag.id,
                    slug: ag.slug,
                    name: ag.name,
                    short_name: ag.short_name,
                    respondent_count: sub.respondent_count,
                    eligible_visit_count: eligible,
                    response_rate_percent: round_percent(sub.respondent_count, eligible),
                    ikm_value: sub.ikm_value,
                    service_grade: sub.service_grade,
                    service_label: sub.service_label,
                }
            } else {
                AgencyIkmOverviewItem {
                    agency_id: ag.id,
                    slug: ag.slug,
                    name: ag.name,
                    short_name: ag.short_name,
                    respondent_count: 0,
                    eligible_visit_count: eligible,
                    response_rate_percent: 0.0,
                    ikm_value: 0.0,
                    service_grade: None,
                    service_label: "Belum Ada Responden".to_owned(),
                }
            }
        })
        .collect();

    by_agency.sort_by(|a, b| {
        b.ikm_value
            .partial_cmp(&a.ikm_value)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.respondent_count.cmp(&a.respondent_count))
            .then_with(|| a.name.cmp(&b.name))
    });

    let agg = aggregate_ikm_from_sums(sums_row.respondent_count, sums_row.sums_array());

    Ok(ParentIkmReport {
        period: ReportPeriod {
            from: filters.from,
            to: filters.to,
            timezone,
        },
        respondent_count: agg.respondent_count,
        eligible_visit_count: total_eligible,
        response_rate_percent: round_percent(agg.respondent_count, total_eligible),
        nrr_weighted: agg.nrr_weighted,
        ikm_value: agg.ikm_value,
        service_grade: agg.service_grade,
        service_label: agg.service_label,
        elements: agg.elements,
        by_agency,
    })
}
