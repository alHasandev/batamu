use app::models::{Agency, Department, User, Visit};
use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::prelude::*;

fn minimal_pdf_bytes() -> Vec<u8> {
    b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n".to_vec()
}

#[laravel::test]
async fn s3_storage_validates_mime_size_uploads_and_isolates_downloads(app: Application) -> laravel::Result<()> {
    let s3 = storage::fake("s3")?;

    let agency_a = Agency::factory().create().await?;
    let dept_a = Department::factory().for_agency(&agency_a).create().await?;
    let visit_a = Visit::factory()
        .for_agency_department(&agency_a, &dept_a)
        .create()
        .await?;

    let agency_b = Agency::factory().create().await?;

    let admin_a = User::factory().agency_admin(&agency_a).create().await?;
    let host_a = User::factory().approver_host(&agency_a).create().await?;
    let admin_b = User::factory().agency_admin(&agency_b).create().await?;
    let super_admin = User::factory().super_admin().create().await?;

    // Reject plain text masquerading as PDF/image (magic-byte check).
    app.post(format!("/api/v1/agency/visits/{}/attachments/letter", visit_a.id))
        .acting_as(&admin_a)
        .attach("file", Attachment::from_data(b"not a pdf at all".to_vec(), "fake.pdf"))
        .await
        .assert_invalid(&["file"]);

    // Reject oversized photo (> 2 MB).
    app.post(format!("/api/v1/agency/visits/{}/attachments/photo", visit_a.id))
        .acting_as(&admin_a)
        .attach("file", Attachment::fake("big.png", 2_500))
        .await
        .assert_invalid(&["file"]);

    // Upload valid PNG photo (<= 2 MB) to scoped S3 key.
    let photo_res = app
        .post(format!("/api/v1/agency/visits/{}/attachments/photo", visit_a.id))
        .acting_as(&admin_a)
        .attach("file", Attachment::fake_image("tamu.png", 320, 240))
        .await;

    let expected_photo_key = format!("agencies/{}/visits/{}/photo.png", agency_a.id, visit_a.id);
    photo_res
        .assert_ok()
        .assert_json_path("object_key", &expected_photo_key);
    s3.assert_exists(&expected_photo_key).await;

    // Upload valid PDF letter (<= 5 MB) to scoped S3 key.
    let pdf_bytes = minimal_pdf_bytes();
    let letter_res = app
        .post(format!("/api/v1/agency/visits/{}/attachments/letter", visit_a.id))
        .acting_as(&admin_a)
        .attach("file", Attachment::from_data(pdf_bytes.clone(), "surat.pdf"))
        .await;

    let expected_letter_key = format!("agencies/{}/visits/{}/letter.pdf", agency_a.id, visit_a.id);
    letter_res
        .assert_ok()
        .assert_json_path("object_key", &expected_letter_key);
    s3.assert_contents(&expected_letter_key, &pdf_bytes).await;

    // Authorized same-OPD user gets protected download bytes & temporary signed URL.
    let download_res = app
        .get(format!("/api/v1/agency/visits/{}/attachments/letter", visit_a.id))
        .acting_as(&host_a)
        .await;
    download_res.assert_ok();
    assert_eq!(download_res.text(), String::from_utf8_lossy(&pdf_bytes));

    app.get(format!(
        "/api/v1/agency/visits/{}/attachments/letter?mode=signed",
        visit_a.id
    ))
    .acting_as(&host_a)
    .await
    .assert_ok()
    .assert_json_path_where("url", |url: String| url.contains(&expected_letter_key))
    .assert_json_path("expires_in_seconds", 300);

    // Cross-OPD gets 404; super_admin gets 403.
    app.get(format!("/api/v1/agency/visits/{}/attachments/letter", visit_a.id))
        .acting_as(&admin_b)
        .await
        .assert_not_found();

    app.get(format!("/api/v1/agency/visits/{}/attachments/letter", visit_a.id))
        .acting_as(&super_admin)
        .await
        .assert_forbidden();

    Ok(())
}
