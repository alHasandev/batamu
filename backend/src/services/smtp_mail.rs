use std::time::Duration;

use laravel::Error;
use laravel::mail::{Email, SentMessage, Transport};
use lettre::address::{Address as LettreAddress, Envelope};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};

use crate::config::mail::SmtpSettings;

pub struct SmtpTransport {
    mailer: AsyncSmtpTransport<Tokio1Executor>,
}

impl SmtpTransport {
    pub fn from_settings(settings: &SmtpSettings) -> laravel::Result<Self> {
        let mut builder = match settings.encryption.as_str() {
            "tls" | "smtps" => AsyncSmtpTransport::<Tokio1Executor>::relay(&settings.host)
                .map_err(|err| Error::new(500, err).context("Konfigurasi SMTP TLS tidak valid."))?
                .port(settings.port),
            "starttls" => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&settings.host)
                .map_err(|err| Error::new(500, err).context("Konfigurasi SMTP STARTTLS tidak valid."))?
                .port(settings.port),
            "none" | "plain" => {
                AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&settings.host).port(settings.port)
            }
            other => {
                return Err(laravel::abort_with(
                    500,
                    format!("Mode enkripsi SMTP '{other}' tidak dikenal (gunakan none, starttls, atau tls)."),
                ));
            }
        };

        if let (Some(username), Some(password)) = (&settings.username, &settings.password) {
            builder = builder.credentials(Credentials::new(username.clone(), password.clone()));
        }

        let mailer = builder.timeout(Some(Duration::from_secs(15))).build();

        Ok(Self { mailer })
    }
}

impl Transport for SmtpTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let from = email
            .from()
            .email()
            .parse::<LettreAddress>()
            .map_err(|err| Error::new(500, err).context("Alamat pengirim email SMTP tidak valid."))?;

        let mut recipients = Vec::with_capacity(email.to().len() + email.cc().len() + email.bcc().len());
        for addr in email.to().iter().chain(email.cc()).chain(email.bcc()) {
            let parsed = addr
                .email()
                .parse::<LettreAddress>()
                .map_err(|err| Error::new(500, err).context("Alamat penerima email SMTP tidak valid."))?;
            recipients.push(parsed);
        }

        let envelope = Envelope::new(Some(from), recipients)
            .map_err(|err| Error::new(500, err).context("Amplop pengiriman SMTP tidak valid."))?;
        let mime_bytes = email.to_mime().await?;

        self.mailer
            .send_raw(&envelope, &mime_bytes)
            .await
            .map_err(|err| Error::new(502, err).context("Gagal mengirim email melalui server SMTP."))?;

        Ok(SentMessage::new(email.id()))
    }
}
