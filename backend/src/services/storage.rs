use laravel::http::UploadedFile;
use laravel::storage::{self, Disk, FileResponse};
use laravel::str::Uuid;
use laravel::time::ExactDuration;
use laravel::validation::InvalidInput;

pub const DISK_NAME: &str = "s3";
pub const MAX_PHOTO_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_LETTER_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_LOGO_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachmentKind {
    VisitPhoto,
    VisitLetter,
    AgencyLogo,
}

impl AttachmentKind {
    pub fn field_name(self) -> &'static str {
        match self {
            Self::VisitPhoto => "photo",
            Self::VisitLetter => "letter",
            Self::AgencyLogo => "logo",
        }
    }

    pub fn max_bytes(self) -> u64 {
        match self {
            Self::VisitPhoto => MAX_PHOTO_BYTES,
            Self::VisitLetter => MAX_LETTER_BYTES,
            Self::AgencyLogo => MAX_LOGO_BYTES,
        }
    }

    pub fn allowed_extension(self, content_type: &str) -> Option<&'static str> {
        match (self, content_type) {
            (Self::VisitPhoto, "image/jpeg") => Some("jpg"),
            (Self::VisitPhoto, "image/png") => Some("png"),
            (Self::VisitLetter, "application/pdf") => Some("pdf"),
            (Self::VisitLetter, "image/jpeg") => Some("jpg"),
            (Self::VisitLetter, "image/png") => Some("png"),
            (Self::AgencyLogo, "image/png") => Some("png"),
            (Self::AgencyLogo, "image/jpeg") => Some("jpg"),
            (Self::AgencyLogo, "image/webp") => Some("webp"),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedAttachment {
    pub content_type: String,
    pub extension: &'static str,
    pub size: u64,
}

pub fn disk() -> laravel::Result<Disk> {
    storage::disk(DISK_NAME)
}

pub fn visit_photo_key(agency_id: Uuid, visit_id: Uuid, ext: &str) -> String {
    format!("agencies/{agency_id}/visits/{visit_id}/photo.{ext}")
}

pub fn visit_letter_key(agency_id: Uuid, visit_id: Uuid, ext: &str) -> String {
    format!("agencies/{agency_id}/visits/{visit_id}/letter.{ext}")
}

pub fn agency_logo_key(agency_id: Uuid, ext: &str) -> String {
    format!("agencies/{agency_id}/branding/logo.{ext}")
}

pub fn is_scoped_to_agency(object_key: &str, agency_id: Uuid) -> bool {
    let prefix = format!("agencies/{agency_id}/");
    object_key.starts_with(&prefix) && !object_key.contains("..")
}

/// Validates an uploaded file strictly from sniffed magic bytes (`UploadedFile::content_type()`)
/// and size constraints rather than trusting the client-supplied MIME header or filename.
pub fn validate_uploaded_file(
    file: &UploadedFile,
    kind: AttachmentKind,
    field: &str,
) -> Result<ValidatedAttachment, InvalidInput> {
    let size = file.size();

    if size == 0 {
        return Err(InvalidInput::new().with(field, "Berkas unggahan tidak boleh kosong."));
    }

    let max_bytes = kind.max_bytes();
    if size > max_bytes {
        let max_mb = max_bytes / (1024 * 1024);
        return Err(InvalidInput::new().with(field, format!("Ukuran berkas melebihi batas maksimal {max_mb} MB.")));
    }

    let Some(content_type) = file.content_type() else {
        return Err(InvalidInput::new().with(field, "Format berkas tidak dikenali dari konten biner."));
    };

    let Some(extension) = kind.allowed_extension(content_type) else {
        return Err(InvalidInput::new().with(
            field,
            format!(
                "Tipe berkas '{content_type}' tidak diizinkan untuk {}.",
                kind.field_name()
            ),
        ));
    };

    Ok(ValidatedAttachment {
        content_type: content_type.to_owned(),
        extension,
        size,
    })
}

pub async fn store_visit_attachment(
    agency_id: Uuid,
    visit_id: Uuid,
    kind: AttachmentKind,
    file: &UploadedFile,
    field: &str,
) -> laravel::Result<String> {
    let validated = validate_uploaded_file(file, kind, field)?;
    let key = match kind {
        AttachmentKind::VisitPhoto => visit_photo_key(agency_id, visit_id, validated.extension),
        AttachmentKind::VisitLetter => visit_letter_key(agency_id, visit_id, validated.extension),
        AttachmentKind::AgencyLogo => agency_logo_key(agency_id, validated.extension),
    };

    let bytes = file.bytes().await?;
    disk()?.put(&key, bytes).await?;
    Ok(key)
}

pub async fn store_agency_logo(agency_id: Uuid, file: &UploadedFile, field: &str) -> laravel::Result<String> {
    let validated = validate_uploaded_file(file, AttachmentKind::AgencyLogo, field)?;
    let key = agency_logo_key(agency_id, validated.extension);
    let bytes = file.bytes().await?;
    disk()?.put(&key, bytes).await?;
    Ok(key)
}

pub fn protected_download(agency_id: Uuid, object_key: &str) -> laravel::Result<FileResponse> {
    laravel::abort_unless(is_scoped_to_agency(object_key, agency_id), 403)?;
    disk()?.download(object_key)
}

pub async fn temporary_signed_url(
    agency_id: Uuid,
    object_key: &str,
    expires_in: ExactDuration,
) -> laravel::Result<String> {
    laravel::abort_unless(is_scoped_to_agency(object_key, agency_id), 403)?;
    disk()?.temporary_url(object_key, expires_in).await
}

pub async fn delete_if_present(object_key: Option<&str>) -> laravel::Result<()> {
    let Some(key) = object_key.filter(|k| !k.is_empty()) else {
        return Ok(());
    };
    let s3 = disk()?;
    if s3.exists(key).await? {
        s3.delete(key).await?;
    }
    Ok(())
}
