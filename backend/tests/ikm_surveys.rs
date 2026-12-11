use app::models::{Agency, Department, SurveyChannel, User, Visit, VisitStatus, VisitSurvey};
use app::services::pii;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test]
async fn public_visitor_can_submit_ikm_survey_after_checkout_and_rejects_invalid_or_duplicate(
    app: Application,
) -> laravel::Result<()> {
    let agency = Agency::factory().create().await?;
    let dept = Department::factory().for_agency(&agency).create().await?;

    let token_approved = "ikm-token-approved-001";
    let visit_approved = create!(Visit::factory()
    .for_agency_department(&agency, &dept)
    .status(VisitStatus::Approved) {
        visit_code: "VST-20261211-IKM001".to_owned(),
        tracking_token_hash: Some(pii::hash_tracking_token(token_approved)),
    })
    .await?;

    // Not checked out yet -> 409
    app.post(format!(
        "/api/v1/public/visits/{}/survey?token={token_approved}",
        visit_approved.visit_code
    ))
    .json(json!({
        "u1_persyaratan": 4,
        "u2_prosedur": 4,
        "u3_waktu": 4,
        "u4_biaya": 4,
        "u5_produk": 4,
        "u6_kompetensi": 4,
        "u7_perilaku": 4,
        "u8_pengaduan": 4,
        "u9_sarana": 4
    }))
    .await
    .assert_status(409);

    let detail_before = app
        .get(format!(
            "/api/v1/public/visits/{}?token={token_approved}",
            visit_approved.visit_code
        ))
        .await;
    detail_before.assert_ok();
    assert_eq!(detail_before.json()["survey_eligible"], json!(false));

    let token_done = "ikm-token-checkedout-002";
    let visit_done = create!(Visit::factory()
    .for_agency_department(&agency, &dept)
    .status(VisitStatus::CheckedOut) {
        visit_code: "VST-20261211-IKM002".to_owned(),
        tracking_token_hash: Some(pii::hash_tracking_token(token_done)),
    })
    .await?;

    // Score out of range 1..=4 -> 422
    app.post(format!(
        "/api/v1/public/visits/{}/survey?token={token_done}",
        visit_done.visit_code
    ))
    .json(json!({
        "u1_persyaratan": 5,
        "u2_prosedur": 4,
        "u3_waktu": 4,
        "u4_biaya": 4,
        "u5_produk": 4,
        "u6_kompetensi": 4,
        "u7_perilaku": 4,
        "u8_pengaduan": 4,
        "u9_sarana": 4
    }))
    .await
    .assert_unprocessable();

    // Valid submission -> 201 Created
    let created = app
        .post(format!(
            "/api/v1/public/visits/{}/survey?token={token_done}",
            visit_done.visit_code
        ))
        .json(json!({
            "u1_persyaratan": 4,
            "u2_prosedur": 4,
            "u3_waktu": 3,
            "u4_biaya": 4,
            "u5_produk": 4,
            "u6_kompetensi": 4,
            "u7_perilaku": 4,
            "u8_pengaduan": 3,
            "u9_sarana": 4,
            "feedback_comment": "Layanan sangat membantu dan cepat.",
            "submitted_channel": "web_tracking"
        }))
        .await;
    created.assert_status(201);
    let body = created.json();
    assert_eq!(body["survey_eligible"], json!(true));
    assert_eq!(body["survey"]["service_grade"], json!("A"));
    assert_eq!(body["survey"]["service_label"], json!("Sangat Baik"));
    assert_eq!(body["survey"]["submitted_channel"], json!("web_tracking"));
    assert_eq!(
        body["survey"]["feedback_comment"],
        json!("Layanan sangat membantu dan cepat.")
    );

    // Duplicate submission -> 409
    app.post(format!(
        "/api/v1/public/visits/{}/survey?token={token_done}",
        visit_done.visit_code
    ))
    .json(json!({
        "u1_persyaratan": 4,
        "u2_prosedur": 4,
        "u3_waktu": 4,
        "u4_biaya": 4,
        "u5_produk": 4,
        "u6_kompetensi": 4,
        "u7_perilaku": 4,
        "u8_pengaduan": 4,
        "u9_sarana": 4
    }))
    .await
    .assert_status(409);

    assert_eq!(
        VisitSurvey::query()
            .filter(VisitSurvey::visit_id.eq(visit_done.id))
            .count()
            .await?,
        1
    );
    Ok(())
}

#[laravel::test]
async fn agency_and_parent_ikm_reports_aggregate_accurately_and_enforce_rbac(app: Application) -> laravel::Result<()> {
    app.get("/api/v1/agency/reports/ikm").await.assert_unauthorized();
    app.get("/api/v1/parent/reports/ikm").await.assert_unauthorized();

    let agency_a = create!(Agency::factory() {
        slug: "ikm-opd-a",
        name: "OPD IKM A",
        short_name: "OPD-A",
    })
    .await?;
    let dept_a = create!(Department::factory().for_agency(&agency_a) {
        name: "Bidang Pelayanan",
        code: "YAN",
    })
    .await?;

    let agency_b = create!(Agency::factory() {
        slug: "ikm-opd-b",
        name: "OPD IKM B",
        short_name: "OPD-B",
    })
    .await?;
    let dept_b = create!(Department::factory().for_agency(&agency_b) {
        name: "Sekretariat B",
        code: "SEK-B",
    })
    .await?;

    let admin_a = User::factory().agency_admin(&agency_a).create().await?;
    let exec_a = User::factory().agency_executive(&agency_a).create().await?;
    let recep_a = User::factory().receptionist(&agency_a).create().await?;
    let super_admin = User::factory().super_admin().create().await?;
    let parent_exec = User::factory().parent_executive().create().await?;

    let v_a = Visit::factory()
        .for_agency_department(&agency_a, &dept_a)
        .status(VisitStatus::CheckedOut)
        .create()
        .await?;
    let _s_a = create!(VisitSurvey::factory().for_visit(&v_a) {
        u1_persyaratan: 4,
        u2_prosedur: 4,
        u3_waktu: 4,
        u4_biaya: 4,
        u5_produk: 4,
        u6_kompetensi: 4,
        u7_perilaku: 4,
        u8_pengaduan: 4,
        u9_sarana: 4,
        nrr_score: 4.0,
        ikm_value: 100.0,
        service_grade: "A".to_owned(),
        feedback_comment: Some("Mantap OPD A".to_owned()),
        submitted_channel: SurveyChannel::WebTracking,
    })
    .await?;

    let v_b = Visit::factory()
        .for_agency_department(&agency_b, &dept_b)
        .status(VisitStatus::CheckedOut)
        .create()
        .await?;
    let _s_b = create!(VisitSurvey::factory().for_visit(&v_b) {
        u1_persyaratan: 3,
        u2_prosedur: 3,
        u3_waktu: 3,
        u4_biaya: 3,
        u5_produk: 3,
        u6_kompetensi: 3,
        u7_perilaku: 3,
        u8_pengaduan: 3,
        u9_sarana: 3,
        nrr_score: 3.0,
        ikm_value: 75.0,
        service_grade: "C".to_owned(),
        feedback_comment: Some("Perlu percepatan antrean".to_owned()),
        submitted_channel: SurveyChannel::Kiosk,
    })
    .await?;

    // Receptionist cannot view IKM report
    app.get("/api/v1/agency/reports/ikm")
        .acting_as(&recep_a)
        .await
        .assert_forbidden();

    // Agency Executive & Admin can view their own agency IKM (only 1 respondent, isolated from OPD B)
    let agency_res = app.get("/api/v1/agency/reports/ikm").acting_as(&exec_a).await;
    agency_res.assert_ok();
    let agency_json = agency_res.json();
    assert_eq!(agency_json["respondent_count"], json!(1));
    assert_eq!(agency_json["eligible_visit_count"], json!(1));
    assert_eq!(agency_json["ikm_value"], json!(100.0));
    assert_eq!(agency_json["service_grade"], json!("A"));
    assert_eq!(agency_json["by_department"][0]["department_code"], json!("YAN"));
    assert_eq!(
        agency_json["recent_feedbacks"][0]["feedback_comment"],
        json!("Mantap OPD A")
    );

    // Agency Admin cannot view parent IKM report
    app.get("/api/v1/parent/reports/ikm")
        .acting_as(&admin_a)
        .await
        .assert_forbidden();

    // Parent Executive & Super Admin see combined IKM across OPD A (100) and OPD B (75) => 87.5 (Grade B)
    let parent_res = app.get("/api/v1/parent/reports/ikm").acting_as(&parent_exec).await;
    parent_res.assert_ok();
    let parent_json = parent_res.json();
    assert_eq!(parent_json["respondent_count"], json!(2));
    assert_eq!(parent_json["ikm_value"], json!(87.5));
    assert_eq!(parent_json["service_grade"], json!("B"));

    app.get("/api/v1/parent/reports/ikm")
        .acting_as(&super_admin)
        .await
        .assert_ok();

    Ok(())
}
