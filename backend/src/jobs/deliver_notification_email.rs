use laravel::mail;
use laravel::model::update;
use laravel::queue::{Queueable, job};
use laravel::str::Uuid;

use crate::mail::VisitNotificationMail;
use crate::models::{Notification, NotificationStatus};

#[derive(Clone, Debug, Queueable)]
pub struct DeliverNotificationEmail {
    pub notification_id: Uuid,
    pub subject: String,
    pub html_body: String,
    pub text_body: String,
}

#[job(
    name = "notifications.deliver_email",
    queue = "mail",
    tries = 3,
    backoff = [10.seconds(), 60.seconds()]
)]
impl DeliverNotificationEmail {
    pub async fn handle(self) -> laravel::Result<()> {
        let Some(mut notification) = Notification::find(self.notification_id).await? else {
            return Ok(());
        };

        if notification.status == NotificationStatus::Sent {
            return Ok(());
        }

        let mailable = VisitNotificationMail {
            subject: self.subject,
            html_body: self.html_body,
            text_body: self.text_body,
        };

        match mail::to(&notification.recipient).send(mailable).await {
            Ok(_) => {
                update!(notification {
                    status: NotificationStatus::Sent,
                    sent_at: Some(laravel::now().timestamp()),
                    last_error: None::<String>,
                })
                .await?;
                Ok(())
            }
            Err(err) => {
                let _ = update!(notification {
                    last_error: Some(err.to_string()),
                })
                .await;
                Err(err)
            }
        }
    }

    pub async fn failed(self, error: &laravel::Error) -> laravel::Result<()> {
        if let Some(mut notification) = Notification::find(self.notification_id).await? {
            update!(notification {
                status: NotificationStatus::Failed,
                last_error: Some(error.to_string()),
            })
            .await?;
        }
        Ok(())
    }
}
