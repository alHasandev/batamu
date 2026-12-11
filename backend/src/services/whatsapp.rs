use std::future::Future;
use std::pin::Pin;

use crate::services::pii;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhatsAppMessage {
    pub to_phone: String,
    pub template: String,
    pub body: String,
    pub metadata: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhatsAppDeliveryResult {
    pub delivered: bool,
    pub driver: &'static str,
    pub external_id: Option<String>,
}

/// Phase 1 plug-in contract for WhatsApp Gateway providers (Fonnte / Wablas / Cloud API in Phase 2).
pub trait WhatsAppDriver: Send + Sync + 'static {
    fn driver_name(&self) -> &'static str;

    fn is_enabled(&self) -> bool;

    fn send<'a>(&'a self, message: &'a WhatsAppMessage) -> BoxFuture<'a, laravel::Result<WhatsAppDeliveryResult>>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct StubWhatsAppDriver;

impl WhatsAppDriver for StubWhatsAppDriver {
    fn driver_name(&self) -> &'static str {
        "stub"
    }

    fn is_enabled(&self) -> bool {
        false
    }

    fn send<'a>(&'a self, message: &'a WhatsAppMessage) -> BoxFuture<'a, laravel::Result<WhatsAppDeliveryResult>> {
        Box::pin(async move {
            let masked = pii::mask_phone(&message.to_phone);
            tracing::info!(
                driver = "stub",
                template = %message.template,
                recipient = %masked,
                "WhatsAppGateway stub invoked (driver belum diaktifkan pada Fase 1)"
            );

            Ok(WhatsAppDeliveryResult {
                delivered: false,
                driver: "stub",
                external_id: None,
            })
        })
    }
}
