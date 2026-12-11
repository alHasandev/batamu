use laravel::db;
use laravel::http::Created;
use laravel::model::create;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{InvalidInput, ValidRequest};
use serde_json::json;

use crate::actions::visits::record_visit_event;
use crate::domain::ikm::{IkmScores, calculate_survey_metrics};
use crate::http::handlers::public::{
    OptionalTrackingTokenQuery, PublicVisitDetailResponse, build_public_visit_detail, load_public_visit_by_token,
};
use crate::models::{SurveyChannel, VisitStatus, VisitSurvey};

#[laravel::input]
#[validate(anyone)]
pub struct StorePublicVisitSurveyInput {
    pub token: Option<String>,
    #[validate(min_value(1), max_value(4))]
    pub u1_persyaratan: i16,
    #[validate(min_value(1), max_value(4))]
    pub u2_prosedur: i16,
    #[validate(min_value(1), max_value(4))]
    pub u3_waktu: i16,
    #[validate(min_value(1), max_value(4))]
    pub u4_biaya: i16,
    #[validate(min_value(1), max_value(4))]
    pub u5_produk: i16,
    #[validate(min_value(1), max_value(4))]
    pub u6_kompetensi: i16,
    #[validate(min_value(1), max_value(4))]
    pub u7_perilaku: i16,
    #[validate(min_value(1), max_value(4))]
    pub u8_pengaduan: i16,
    #[validate(min_value(1), max_value(4))]
    pub u9_sarana: i16,
    #[validate(max_length(1000))]
    pub feedback_comment: Option<String>,
    pub submitted_channel: Option<SurveyChannel>,
}

pub async fn store(
    Params(code): Params<String>,
    Query(query): Query<OptionalTrackingTokenQuery>,
    input: ValidRequest<StorePublicVisitSurveyInput>,
) -> laravel::Result<Created<PublicVisitDetailResponse>> {
    rate_limit::attempt(
        &format!("public_visit_survey:{}", input.request().ip()),
        Limit::per_minute(20),
    )
    .await??;

    let token = input.token.as_deref().or(query.token.as_deref()).unwrap_or("");
    let visit = load_public_visit_by_token(&code, token).await?;

    if !matches!(
        visit.status,
        VisitStatus::CheckedOut | VisitStatus::AutoClosedUnreported
    ) {
        laravel::abort!(
            409,
            "Survei Kepuasan Masyarakat hanya dapat diisi setelah kunjungan selesai (check-out)."
        );
    }

    let existing = VisitSurvey::query()
        .filter(VisitSurvey::visit_id.eq(visit.id))
        .first()
        .await?;
    if existing.is_some() {
        laravel::abort!(
            409,
            "Survei Kepuasan Masyarakat untuk kunjungan ini sudah pernah dikirim."
        );
    }

    let scores = IkmScores {
        u1_persyaratan: input.u1_persyaratan,
        u2_prosedur: input.u2_prosedur,
        u3_waktu: input.u3_waktu,
        u4_biaya: input.u4_biaya,
        u5_produk: input.u5_produk,
        u6_kompetensi: input.u6_kompetensi,
        u7_perilaku: input.u7_perilaku,
        u8_pengaduan: input.u8_pengaduan,
        u9_sarana: input.u9_sarana,
    };

    if let Err(msg) = scores.validate() {
        return Err(InvalidInput::new().with("u1_persyaratan", msg).into());
    }

    let metrics = calculate_survey_metrics(&scores);
    let comment = input
        .feedback_comment
        .as_deref()
        .map(str::trim)
        .filter(|val| !val.is_empty())
        .map(str::to_owned);
    let channel = input.submitted_channel.unwrap_or(SurveyChannel::WebTracking);
    let now = laravel::now().timestamp();

    let visit_id = visit.id;
    let agency_id = visit.agency_id;
    let department_id = visit.department_id;

    db::transaction(async |_| {
        let _survey = create!(VisitSurvey {
            agency_id,
            department_id,
            visit_id,
            u1_persyaratan: scores.u1_persyaratan,
            u2_prosedur: scores.u2_prosedur,
            u3_waktu: scores.u3_waktu,
            u4_biaya: scores.u4_biaya,
            u5_produk: scores.u5_produk,
            u6_kompetensi: scores.u6_kompetensi,
            u7_perilaku: scores.u7_perilaku,
            u8_pengaduan: scores.u8_pengaduan,
            u9_sarana: scores.u9_sarana,
            nrr_score: metrics.nrr_score,
            ikm_value: metrics.ikm_value,
            service_grade: metrics.service_grade.clone(),
            feedback_comment: comment.clone(),
            submitted_channel: channel,
            submitted_at: now,
        })
        .await?;

        record_visit_event(
            visit_id,
            agency_id,
            "visit.survey_submitted",
            None,
            comment,
            json!({
                "ikm_value": metrics.ikm_value,
                "service_grade": metrics.service_grade,
                "submitted_channel": channel,
            }),
        )
        .await?;

        Ok::<_, laravel::Error>(())
    })
    .await?;

    let detail = build_public_visit_detail(visit).await?;
    Ok(Created(detail))
}
