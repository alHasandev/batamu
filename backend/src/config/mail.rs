use std::fmt;

use laravel::config::mail::{Mail, MailerConfig};
use laravel::config::{self, Env};

#[derive(Clone)]
pub struct SmtpSettings {
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
    pub encryption: String,
}

impl fmt::Debug for SmtpSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SmtpSettings")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "[redacted]"))
            .field("encryption", &self.encryption)
            .finish()
    }
}

impl SmtpSettings {
    pub fn from_env(env: &Env) -> Self {
        let host = env
            .get::<String>("MAIL_HOST")
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "127.0.0.1".to_owned());
        let port = env.get::<u16>("MAIL_PORT").unwrap_or(1025);
        let username = env
            .get::<String>("MAIL_USERNAME")
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty());
        let password = env
            .get::<String>("MAIL_PASSWORD")
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty());

        let default_encryption = match port {
            465 => "tls",
            587 => "starttls",
            _ => "none",
        };
        let encryption = env
            .get::<String>("MAIL_ENCRYPTION")
            .map(|v| v.trim().to_ascii_lowercase())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| default_encryption.to_owned());

        Self {
            host,
            port,
            username,
            password,
            encryption,
        }
    }
}

#[config::section]
fn mail(env: &Env) -> Mail {
    let mut mail = Mail::from_env(env);
    let smtp_settings = SmtpSettings::from_env(env);

    mail.add_mailer("smtp", MailerConfig::custom("smtp").settings(smtp_settings));

    mail
}
