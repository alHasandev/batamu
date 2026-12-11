use app::models::{Agency, AuditLog, Department, Visit};
use app::services::pii::{
    PiiCipher, PiiCryptoError, generate_tracking_token, hash_tracking_token, mask_id_doc_number, mask_phone,
    verify_tracking_token,
};
use laravel::model::create;
use laravel::testing::prelude::*;

#[test]
fn aes_256_gcm_roundtrip_and_unique_nonces() {
    let cipher =
        PiiCipher::from_env_value("base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=").expect("valid base64 key");

    let nik = "3273010101900001";
    let ct1 = cipher.encrypt_str(nik).expect("first encrypt");
    let ct2 = cipher.encrypt_str(nik).expect("second encrypt");

    assert_eq!(ct1.len(), 12 + nik.len() + 16);
    assert_eq!(ct2.len(), 12 + nik.len() + 16);
    assert_ne!(ct1[..12], ct2[..12], "each encryption must use a fresh 96-bit nonce");
    assert_ne!(ct1, ct2);

    assert_eq!(cipher.decrypt_str(&ct1).expect("decrypt ct1"), nik);
    assert_eq!(cipher.decrypt_str(&ct2).expect("decrypt ct2"), nik);
}

#[test]
fn aes_256_gcm_rejects_tampering_truncation_and_bad_keys() {
    assert!(matches!(PiiCipher::from_env_value(""), Err(PiiCryptoError::MissingKey)));
    assert!(matches!(
        PiiCipher::from_env_value("base64:c2hvcnQ="),
        Err(PiiCryptoError::InvalidKeyLength)
    ));

    let cipher = PiiCipher::from_raw_key([7u8; 32]);
    let mut blob = cipher.encrypt_str("081234567890").expect("encrypt");
    let last_idx = blob.len() - 1;
    blob[last_idx] ^= 0x01;

    assert!(matches!(
        cipher.decrypt_str(&blob),
        Err(PiiCryptoError::DecryptionFailed)
    ));
    assert!(matches!(
        cipher.decrypt_str(&[0u8; 20]),
        Err(PiiCryptoError::DecryptionFailed)
    ));
}

#[test]
fn masking_hides_middle_characters_safely() {
    assert_eq!(mask_phone("081234567890"), "0812*****890");
    assert_eq!(mask_phone("0812345"), "08***45");
    assert_eq!(mask_phone("0812"), "****");

    assert_eq!(mask_id_doc_number("3273010101900001"), "3273********0001");
    assert_eq!(mask_id_doc_number("A1234567"), "A1****67");
    assert_eq!(mask_id_doc_number("1234"), "****");
}

#[test]
fn tracking_token_uses_csprng_and_sha256_constant_time_verification() {
    let token_a = generate_tracking_token().expect("token a");
    let token_b = generate_tracking_token().expect("token b");
    assert_ne!(token_a, token_b);
    assert!(token_a.len() >= 40);

    let hash_a = hash_tracking_token(&token_a);
    assert_eq!(hash_a.len(), 64);
    assert!(hash_a.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));

    assert!(verify_tracking_token(&token_a, &hash_a));
    assert!(!verify_tracking_token(&token_b, &hash_a));
    assert!(!verify_tracking_token(&token_a, "not-valid-hex"));
    assert!(!verify_tracking_token(&token_a, "abcd"));
}

#[laravel::test]
async fn visits_store_encrypted_pii_blobs_and_masked_columns(_app: Application) -> laravel::Result<()> {
    let agency = Agency::factory().create().await?;
    let department = Department::factory().for_agency(&agency).create().await?;

    let raw_phone = "081299887766";
    let raw_nik = "3273021505920007";

    let visit = Visit::factory()
        .for_agency_department(&agency, &department)
        .with_pii(raw_phone, raw_nik)
        .create()
        .await?;

    let reloaded = Visit::find(visit.id).await?.expect("visit exists");
    let phone_blob = reloaded.visitor_phone_enc.as_deref().expect("phone enc");
    let nik_blob = reloaded.id_doc_number_enc.as_deref().expect("nik enc");

    assert!(!phone_blob.windows(raw_phone.len()).any(|w| w == raw_phone.as_bytes()));
    assert!(!nik_blob.windows(raw_nik.len()).any(|w| w == raw_nik.as_bytes()));
    assert_eq!(reloaded.visitor_phone_masked.as_deref(), Some("0812*****766"));
    assert_eq!(reloaded.id_doc_number_masked.as_deref(), Some("3273********0007"));

    let cipher = PiiCipher::from_config()?;
    assert_eq!(cipher.decrypt_str(phone_blob)?, raw_phone);
    assert_eq!(cipher.decrypt_str(nik_blob)?, raw_nik);

    let _audit = create!(AuditLog::factory() {
        agency_id: Some(agency.id),
        action: "test.crypto_checked",
        target_type: "visit",
        target_id: Some(visit.id),
    })
    .await?;

    Ok(())
}
