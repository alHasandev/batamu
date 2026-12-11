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

#[derive(Clone, Section)]
pub struct SsoBanjarmasinPintar {
    #[env("SSO_BP_ENABLED", default = false)]
    pub enabled: bool,
    #[env("SSO_BP_PROVIDER_NAME", default = "Banjarmasin Pintar")]
    pub provider_name: String,
    #[env("SSO_BP_ISSUER_URL")]
    pub issuer_url: Option<String>,
    #[env("SSO_BP_AUTHORIZE_URL")]
    pub authorize_url: Option<String>,
    #[env("SSO_BP_TOKEN_URL")]
    pub token_url: Option<String>,
    #[env("SSO_BP_USERINFO_URL")]
    pub userinfo_url: Option<String>,
    #[env("SSO_BP_END_SESSION_URL")]
    pub end_session_url: Option<String>,
    #[env("SSO_BP_CLIENT_ID")]
    pub client_id: Option<String>,
    #[env("SSO_BP_CLIENT_SECRET")]
    pub client_secret: Option<String>,
    #[env("SSO_BP_REDIRECT_URI")]
    pub redirect_uri: Option<String>,
    #[env("SSO_BP_SCOPES", default = "openid profile email")]
    pub scopes: String,
    #[env("SSO_BP_FRONTEND_SUCCESS_URL")]
    pub frontend_success_url: Option<String>,
    #[env("FRONTEND_ORIGIN")]
    pub frontend_origin: Option<String>,
    #[env("SSO_BP_ALLOW_GUEST_AUTOFILL", default = true)]
    pub allow_guest_autofill: bool,
    #[env("SSO_BP_CLAIM_NIP", default = "nip")]
    pub claim_nip: String,
    #[env("SSO_BP_CLAIM_NIK", default = "nik")]
    pub claim_nik: String,
    #[env("SSO_BP_CLAIM_PHONE", default = "phone_number")]
    pub claim_phone: String,
    #[env("SSO_BP_CLAIM_INSTANSI", default = "instansi")]
    pub claim_instansi: String,
}

impl fmt::Debug for SsoBanjarmasinPintar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SsoBanjarmasinPintar")
            .field("enabled", &self.enabled)
            .field("provider_name", &self.provider_name)
            .field("issuer_url", &self.issuer_url)
            .field("authorize_url", &self.authorize_url)
            .field("token_url", &self.token_url)
            .field("userinfo_url", &self.userinfo_url)
            .field("client_id", &self.client_id)
            .field("client_secret", &self.client_secret.as_ref().map(|_| "[redacted]"))
            .field("redirect_uri", &self.redirect_uri)
            .field("allow_guest_autofill", &self.allow_guest_autofill)
            .finish()
    }
}
