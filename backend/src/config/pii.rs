use std::fmt;

use laravel::config::Section;

#[derive(Clone, Section)]
pub struct Pii {
    #[env("PII_ENCRYPTION_KEY", required)]
    pub encryption_key: String,
}

impl fmt::Debug for Pii {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pii").field("encryption_key", &"[redacted]").finish()
    }
}
