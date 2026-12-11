use app::models::{Agency, AuditLog, Department, User, Visit};
use laravel::testing::prelude::*;

const TEST_PHONE: &str = "081298765432";
const TEST_NIK: &str = "3273010101900099";

#[laravel::test]
async fn agency_users_are_strictly_isolated_across_opds(app: Application) -> laravel::Result<()> {
    let agency_a = Agency::factory().create().await?;
    let dept_a = Department::factory().for_agency(&agency_a).create().await?;
    let visit_a = Visit::factory()
        .for_agency_department(&agency_a, &dept_a)
        .with_pii(TEST_PHONE, TEST_NIK)
        .create()
        .await?;

    let agency_b = Agency::factory().create().await?;
    let dept_b = Department::factory().for_agency(&agency_b).create().await?;
    let visit_b = Visit::factory()
        .for_agency_department(&agency_b, &dept_b)
        .with_pii("081311112222", "3273099999990001")
        .create()
        .await?;

    let admin_a = User::factory().agency_admin(&agency_a).create().await?;
    let host_a = User::factory().approver_host(&agency_a).create().await?;
    let recep_a = User::factory().receptionist(&agency_a).create().await?;

    // Cross-OPD detail & unmask attempts must return 404 without revealing another OPD's data.
    for actor in [&admin_a, &host_a, &recep_a] {
        app.get(format!("/api/v1/agency/visits/{}", visit_b.id))
            .acting_as(actor)
            .await
            .assert_not_found();

        app.post(format!("/api/v1/agency/visits/{}/unmask-pii", visit_b.id))
            .acting_as(actor)
            .json(json!({ "reason": "cross tenant probe" }))
            .await
            .assert_not_found();
    }

    // Collection list returns only OPD A's visits and masked PII only.
    let list_res = app.get("/api/v1/agency/visits").acting_as(&host_a).await;
    list_res
        .assert_ok()
        .assert_json_count_at("data", 1)
        .assert_json_path("data.0.id", visit_a.id.to_string())
        .assert_json_path("data.0.visitor_phone_masked", "0812*****432")
        .assert_json_path("data.0.id_doc_number_masked", "3273********0099")
        .assert_json_missing_path("data.0.visitor_phone_enc")
        .assert_json_missing_path("data.0.id_doc_number_enc")
        .assert_json_missing_path("data.0.tracking_token_hash");

    // Verify zero audit log entries were written for denied cross-OPD unmask attempts.
    let cross_audit = AuditLog::query()
        .filter(AuditLog::action.eq("visit.pii_unmasked"))
        .count()
        .await?;
    assert_eq!(cross_audit, 0);

    Ok(())
}

#[laravel::test]
async fn super_admin_and_executives_are_denied_raw_pii_and_agency_routes(app: Application) -> laravel::Result<()> {
    let agency = Agency::factory().create().await?;
    let dept = Department::factory().for_agency(&agency).create().await?;
    let visit = Visit::factory()
        .for_agency_department(&agency, &dept)
        .with_pii(TEST_PHONE, TEST_NIK)
        .create()
        .await?;

    let super_admin = User::factory().super_admin().create().await?;
    let parent_exec = User::factory().parent_executive().create().await?;
    let agency_exec = User::factory().agency_executive(&agency).create().await?;
    let host = User::factory().approver_host(&agency).create().await?;
    let receptionist = User::factory().receptionist(&agency).create().await?;

    // super_admin and parent executive cannot access /api/v1/agency/* or unmask PII (403).
    for parent_actor in [&super_admin, &parent_exec] {
        app.get("/api/v1/agency/visits")
            .acting_as(parent_actor)
            .await
            .assert_forbidden();

        app.get(format!("/api/v1/agency/visits/{}", visit.id))
            .acting_as(parent_actor)
            .await
            .assert_forbidden();

        app.post(format!("/api/v1/agency/visits/{}/unmask-pii", visit.id))
            .acting_as(parent_actor)
            .json(json!({ "reason": "disallowed inspection" }))
            .await
            .assert_forbidden();
    }

    // OPD executive can never view individual visitor rows or unmask PII.
    app.get(format!("/api/v1/agency/visits/{}", visit.id))
        .acting_as(&agency_exec)
        .await
        .assert_forbidden();
    app.post(format!("/api/v1/agency/visits/{}/unmask-pii", visit.id))
        .acting_as(&agency_exec)
        .await
        .assert_forbidden();

    // Same-OPD approver_host & receptionist see masked PII on GET, but are forbidden from unmasking.
    for role_user in [&host, &receptionist] {
        app.get(format!("/api/v1/agency/visits/{}", visit.id))
            .acting_as(role_user)
            .await
            .assert_ok()
            .assert_json_path("data.visitor_phone_masked", "0812*****432")
            .assert_json_path("data.id_doc_number_masked", "3273********0099");

        app.post(format!("/api/v1/agency/visits/{}/unmask-pii", visit.id))
            .acting_as(role_user)
            .await
            .assert_forbidden();
    }

    Ok(())
}

#[laravel::test]
async fn agency_admin_unmask_pii_decrypts_and_records_mandatory_audit_log(app: Application) -> laravel::Result<()> {
    let agency = Agency::factory().create().await?;
    let dept = Department::factory().for_agency(&agency).create().await?;
    let visit = Visit::factory()
        .for_agency_department(&agency, &dept)
        .with_pii(TEST_PHONE, TEST_NIK)
        .create()
        .await?;

    let admin = User::factory().agency_admin(&agency).create().await?;
    let super_admin = User::factory().super_admin().create().await?;
    let parent_exec = User::factory().parent_executive().create().await?;

    let unmask_res = app
        .post(format!("/api/v1/agency/visits/{}/unmask-pii", visit.id))
        .acting_as(&admin)
        .json(json!({ "reason": "Verifikasi identitas lobi" }))
        .await;

    unmask_res
        .assert_ok()
        .assert_json_path("visit_id", visit.id.to_string())
        .assert_json_path("visitor_phone", TEST_PHONE)
        .assert_json_path("id_doc_number", TEST_NIK);

    let logs = AuditLog::query()
        .filter(
            AuditLog::action.eq("visit.pii_unmasked")
                & AuditLog::agency_id.eq(Some(agency.id))
                & AuditLog::actor_user_id.eq(Some(admin.id))
                & AuditLog::target_id.eq(Some(visit.id)),
        )
        .get()
        .await?;
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].target_type, "visit");
    assert_eq!(
        logs[0].metadata_json["reason"],
        serde_json::json!("Verifikasi identitas lobi")
    );

    // Parent portal /parent/audit-logs exposes metadata without raw PII for super_admin & executive,
    // while denying agency roles.
    app.get("/api/v1/parent/audit-logs")
        .acting_as(&admin)
        .await
        .assert_forbidden();

    for parent_actor in [&super_admin, &parent_exec] {
        let audit_res = app.get("/api/v1/parent/audit-logs").acting_as(parent_actor).await;

        audit_res.assert_ok().assert_json_fragment(json!({
            "action": "visit.pii_unmasked",
            "target_type": "visit",
            "agency_id": agency.id.to_string(),
            "actor_user_id": admin.id.to_string(),
            "target_id": visit.id.to_string(),
        }));

        let body = audit_res.text();
        assert!(!body.contains(TEST_PHONE));
        assert!(!body.contains(TEST_NIK));
    }

    Ok(())
}
