use std::fmt;

use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct ReverseProxy {
    #[env("TRUSTED_PROXIES", separator = ",")]
    pub trusted_proxies: Vec<String>,
    #[env("TRUSTED_HOSTS", separator = ",")]
    pub trusted_hosts: Vec<String>,
}

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

#[derive(Clone, Section)]
pub struct WhatsApp {
    #[env("WHATSAPP_DRIVER", default = "stub")]
    pub driver: String,
    #[env("WHATSAPP_GATEWAY_URL")]
    pub gateway_url: Option<String>,
    #[env("WHATSAPP_API_TOKEN")]
    pub api_token: Option<String>,
}

impl fmt::Debug for WhatsApp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WhatsApp")
            .field("driver", &self.driver)
            .field("gateway_url", &self.gateway_url)
            .field("api_token", &self.api_token.as_ref().map(|_| "[redacted]"))
            .finish()
    }
}
