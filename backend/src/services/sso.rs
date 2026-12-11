use std::collections::BTreeMap;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD as BASE64_STANDARD, URL_SAFE_NO_PAD};
use laravel::cache;
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;

use crate::config::services::SsoBanjarmasinPintar;
use crate::services::pii::PiiCipher;

pub const SSO_PROVIDER_BANJARMASIN_PINTAR: &str = "banjarmasin_pintar";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SsoFlow {
    StaffLogin,
    GuestAutofill,
}

impl SsoFlow {
    pub fn parse_query(raw: Option<&str>) -> Option<Self> {
        match raw.map(str::trim).unwrap_or("staff_login") {
            "" | "staff_login" => Some(Self::StaffLogin),
            "guest_autofill" => Some(Self::GuestAutofill),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SsoAuthState {
    pub flow: SsoFlow,
    pub code_verifier: String,
    pub nonce: String,
    pub return_to: String,
    pub native_redirect: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OidcDiscoveryDoc {
    pub issuer: Option<String>,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub userinfo_endpoint: Option<String>,
    pub end_session_endpoint: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ResolvedOidcEndpoints {
    pub issuer_url: Option<String>,
    pub authorize_url: String,
    pub token_url: String,
    pub userinfo_url: Option<String>,
    pub end_session_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SsoIdentity {
    pub subject: String,
    pub email: Option<String>,
    pub nip: Option<String>,
    pub full_name: Option<String>,
    pub phone: Option<String>,
    pub nik: Option<String>,
    pub origin_instansi: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SsoGuestAutofillPayload {
    pub visitor_name: Option<String>,
    pub visitor_email: Option<String>,
    pub visitor_phone: Option<String>,
    pub visitor_origin: Option<String>,
    pub id_doc_type: Option<String>,
    pub id_doc_number: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TokenExchangeResponse {
    access_token: Option<String>,
    id_token: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum SsoError {
    #[error("Integrasi SSO Banjarmasin Pintar belum diaktifkan.")]
    Disabled,
    #[error("Konfigurasi SSO Banjarmasin Pintar belum lengkap: {0}")]
    Misconfigured(&'static str),
    #[error("Permintaan SSO tidak valid: {0}")]
    InvalidRequest(String),
    #[error("State SSO tidak ditemukan atau sudah kedaluwarsa.")]
    InvalidState,
    #[error("Gagal menghubungi server SSO Banjarmasin Pintar: {0}")]
    Upstream(String),
    #[error("Token identitas SSO tidak valid: {0}")]
    InvalidIdentity(String),
}

pub fn generate_random_urlsafe(num_bytes: usize) -> Result<String, SsoError> {
    let mut buf = vec![0u8; num_bytes];
    getrandom::fill(&mut buf).map_err(|_| SsoError::Upstream("CSPRNG gagal menghasilkan token acak".to_owned()))?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

pub fn pkce_challenge_s256(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

pub fn sanitize_return_to(raw: Option<&str>, default_path: &str) -> String {
    let Some(candidate) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return default_path.to_owned();
    };
    if candidate.starts_with('/')
        && !candidate.starts_with("//")
        && !candidate.contains('\\')
        && !candidate.chars().any(char::is_control)
    {
        candidate.to_owned()
    } else {
        default_path.to_owned()
    }
}

pub fn sanitize_native_redirect(raw: Option<&str>) -> Option<String> {
    let candidate = raw.map(str::trim).filter(|s| !s.is_empty())?;
    let parsed = Url::parse(candidate).ok()?;
    if parsed.scheme().eq_ignore_ascii_case("portaltamu") {
        Some(parsed.to_string())
    } else {
        None
    }
}

pub fn resolve_frontend_base_url(cfg: &SsoBanjarmasinPintar) -> String {
    for raw in [
        cfg.frontend_success_url.as_deref(),
        cfg.frontend_origin.as_deref(),
        Some(laravel::config().app.url.as_str()),
    ]
    .into_iter()
    .flatten()
    {
        let trimmed = raw.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    "http://localhost:8080".to_owned()
}

pub fn resolve_redirect_uri(cfg: &SsoBanjarmasinPintar) -> String {
    if let Some(ref custom) = cfg.redirect_uri {
        let clean = custom.trim();
        if !clean.is_empty() {
            return clean.to_owned();
        }
    }
    let config = laravel::config();
    let base = config.app.url.trim().trim_end_matches('/');
    format!("{base}/api/v1/auth/sso/banjarmasin-pintar/callback")
}

pub fn is_sso_ready(cfg: &SsoBanjarmasinPintar) -> bool {
    if !cfg.enabled {
        return false;
    }
    let has_client = cfg.client_id.as_deref().is_some_and(|s| !s.trim().is_empty());
    let has_issuer = cfg.issuer_url.as_deref().is_some_and(|s| !s.trim().is_empty());
    let has_explicit = cfg.authorize_url.as_deref().is_some_and(|s| !s.trim().is_empty())
        && cfg.token_url.as_deref().is_some_and(|s| !s.trim().is_empty());
    has_client && (has_issuer || has_explicit)
}

fn non_empty(opt: &Option<String>) -> Option<String> {
    opt.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

pub async fn resolve_oidc_endpoints(cfg: &SsoBanjarmasinPintar) -> Result<ResolvedOidcEndpoints, SsoError> {
    if !cfg.enabled {
        return Err(SsoError::Disabled);
    }

    let explicit_auth = non_empty(&cfg.authorize_url);
    let explicit_token = non_empty(&cfg.token_url);
    let explicit_userinfo = non_empty(&cfg.userinfo_url);
    let explicit_end_session = non_empty(&cfg.end_session_url);
    let issuer = non_empty(&cfg.issuer_url);

    if let (Some(authorize_url), Some(token_url)) = (explicit_auth.clone(), explicit_token.clone()) {
        return Ok(ResolvedOidcEndpoints {
            issuer_url: issuer,
            authorize_url,
            token_url,
            userinfo_url: explicit_userinfo,
            end_session_url: explicit_end_session,
        });
    }

    let issuer_url = issuer.ok_or(SsoError::Misconfigured("SSO_BP_ISSUER_URL wajib diisi"))?;
    let discovery_url = format!("{}/.well-known/openid-configuration", issuer_url.trim_end_matches('/'));
    let cache_key = format!(
        "sso:bp:discovery:{}",
        hex::encode(Sha256::digest(discovery_url.as_bytes()))
    );

    let doc: OidcDiscoveryDoc = match cache::get::<OidcDiscoveryDoc>(&cache_key).await {
        Ok(Some(cached)) => cached,
        _ => {
            let client = reqwest::Client::new();
            let resp = client
                .get(&discovery_url)
                .send()
                .await
                .map_err(|e| SsoError::Upstream(format!("discovery gagal: {e}")))?;
            if !resp.status().is_success() {
                return Err(SsoError::Upstream(format!(
                    "discovery merespons HTTP {}",
                    resp.status()
                )));
            }
            let parsed: OidcDiscoveryDoc = resp
                .json()
                .await
                .map_err(|e| SsoError::Upstream(format!("JSON discovery tidak valid: {e}")))?;
            let _ = cache::put(&cache_key, &parsed, 1.hour()).await;
            parsed
        }
    };

    Ok(ResolvedOidcEndpoints {
        issuer_url: Some(issuer_url).or(doc.issuer),
        authorize_url: explicit_auth.unwrap_or(doc.authorization_endpoint),
        token_url: explicit_token.unwrap_or(doc.token_endpoint),
        userinfo_url: explicit_userinfo.or(doc.userinfo_endpoint),
        end_session_url: explicit_end_session.or(doc.end_session_endpoint),
    })
}

pub async fn build_authorization_redirect_url(
    cfg: &SsoBanjarmasinPintar,
    flow: SsoFlow,
    return_to: Option<&str>,
    native_redirect: Option<&str>,
) -> Result<String, SsoError> {
    if flow == SsoFlow::GuestAutofill && !cfg.allow_guest_autofill {
        return Err(SsoError::InvalidRequest(
            "Fitur isi otomatis tamu publik via SSO sedang dinonaktifkan.".to_owned(),
        ));
    }

    let client_id = non_empty(&cfg.client_id).ok_or(SsoError::Misconfigured("SSO_BP_CLIENT_ID wajib diisi"))?;
    let endpoints = resolve_oidc_endpoints(cfg).await?;

    let state = generate_random_urlsafe(24)?;
    let nonce = generate_random_urlsafe(24)?;
    let code_verifier = generate_random_urlsafe(48)?;
    let code_challenge = pkce_challenge_s256(&code_verifier);

    let default_return = match flow {
        SsoFlow::StaffLogin => "/masuk",
        SsoFlow::GuestAutofill => "/",
    };

    let state_record = SsoAuthState {
        flow,
        code_verifier,
        nonce: nonce.clone(),
        return_to: sanitize_return_to(return_to, default_return),
        native_redirect: sanitize_native_redirect(native_redirect),
    };

    cache::put(&format!("sso:bp:state:{state}"), &state_record, 10.minutes())
        .await
        .map_err(|e| SsoError::Upstream(format!("gagal menyimpan state cache: {e}")))?;

    let redirect_uri = resolve_redirect_uri(cfg);
    let scopes = if cfg.scopes.trim().is_empty() {
        "openid profile email"
    } else {
        cfg.scopes.trim()
    };

    let mut url = Url::parse(&endpoints.authorize_url)
        .map_err(|e| SsoError::Upstream(format!("URL authorize tidak valid: {e}")))?;
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", &client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("scope", scopes)
        .append_pair("state", &state)
        .append_pair("nonce", &nonce)
        .append_pair("code_challenge", &code_challenge)
        .append_pair("code_challenge_method", "S256");

    Ok(url.to_string())
}

pub async fn consume_auth_state(state: &str) -> Result<SsoAuthState, SsoError> {
    let clean = state.trim();
    if clean.is_empty() {
        return Err(SsoError::InvalidState);
    }
    let key = format!("sso:bp:state:{clean}");
    match cache::pull::<SsoAuthState>(&key).await {
        Ok(Some(record)) => Ok(record),
        _ => Err(SsoError::InvalidState),
    }
}

fn decode_jwt_payload(jwt: &str) -> Result<BTreeMap<String, Value>, SsoError> {
    let mut parts = jwt.split('.');
    let _header = parts
        .next()
        .ok_or_else(|| SsoError::InvalidIdentity("format id_token tidak valid".to_owned()))?;
    let payload_b64 = parts
        .next()
        .ok_or_else(|| SsoError::InvalidIdentity("payload id_token tidak ditemukan".to_owned()))?;
    let _sig = parts
        .next()
        .ok_or_else(|| SsoError::InvalidIdentity("signature id_token tidak ditemukan".to_owned()))?;

    let decoded = URL_SAFE_NO_PAD
        .decode(payload_b64)
        .map_err(|_| SsoError::InvalidIdentity("encoding base64url payload id_token tidak valid".to_owned()))?;
    serde_json::from_slice(&decoded)
        .map_err(|_| SsoError::InvalidIdentity("JSON payload id_token tidak valid".to_owned()))
}

fn validate_id_token_claims(
    claims: &BTreeMap<String, Value>,
    expected_issuer: Option<&str>,
    expected_client_id: &str,
    expected_nonce: &str,
) -> Result<(), SsoError> {
    if let Some(iss) = expected_issuer
        && let Some(token_iss) = claims.get("iss").and_then(Value::as_str)
        && token_iss.trim_end_matches('/') != iss.trim_end_matches('/')
    {
        return Err(SsoError::InvalidIdentity("issuer id_token tidak cocok".to_owned()));
    }

    if let Some(aud_val) = claims.get("aud") {
        let matches = match aud_val {
            Value::String(s) => s == expected_client_id,
            Value::Array(arr) => arr.iter().any(|item| item.as_str() == Some(expected_client_id)),
            _ => false,
        };
        if !matches {
            return Err(SsoError::InvalidIdentity("audience id_token tidak cocok".to_owned()));
        }
    }

    if let Some(exp) = claims.get("exp").and_then(Value::as_i64) {
        let now_secs = laravel::now().timestamp().as_second();
        if exp < now_secs - 60 {
            return Err(SsoError::InvalidIdentity("id_token sudah kedaluwarsa".to_owned()));
        }
    }

    if let Some(nonce) = claims.get("nonce").and_then(Value::as_str)
        && nonce != expected_nonce
    {
        return Err(SsoError::InvalidIdentity("nonce id_token tidak cocok".to_owned()));
    }

    Ok(())
}

fn claim_str(claims: &BTreeMap<String, Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(val) = claims.get(*key) {
            if let Some(s) = val.as_str() {
                let clean = s.trim();
                if !clean.is_empty() {
                    return Some(clean.to_owned());
                }
            } else if let Some(n) = val.as_i64() {
                return Some(n.to_string());
            }
        }
    }
    None
}

pub async fn exchange_code_and_fetch_identity(
    cfg: &SsoBanjarmasinPintar,
    code: &str,
    auth_state: &SsoAuthState,
) -> Result<SsoIdentity, SsoError> {
    let client_id = non_empty(&cfg.client_id).ok_or(SsoError::Misconfigured("SSO_BP_CLIENT_ID wajib diisi"))?;
    let endpoints = resolve_oidc_endpoints(cfg).await?;
    let redirect_uri = resolve_redirect_uri(cfg);

    let body_form = {
        let mut form_ser = url::form_urlencoded::Serializer::new(String::new());
        form_ser
            .append_pair("grant_type", "authorization_code")
            .append_pair("code", code.trim())
            .append_pair("redirect_uri", &redirect_uri)
            .append_pair("client_id", &client_id)
            .append_pair("code_verifier", &auth_state.code_verifier);
        if let Some(secret) = non_empty(&cfg.client_secret) {
            form_ser.append_pair("client_secret", &secret);
        }
        form_ser.finish()
    };

    let client = reqwest::Client::new();
    let token_resp = client
        .post(&endpoints.token_url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body_form)
        .send()
        .await
        .map_err(|e| SsoError::Upstream(format!("token exchange gagal: {e}")))?;

    if !token_resp.status().is_success() {
        let status = token_resp.status();
        let err_text = token_resp.text().await.unwrap_or_default();
        return Err(SsoError::Upstream(format!(
            "token endpoint merespons HTTP {status}: {err_text}"
        )));
    }

    let token_json: TokenExchangeResponse = token_resp
        .json()
        .await
        .map_err(|e| SsoError::Upstream(format!("respons token JSON tidak valid: {e}")))?;

    let mut merged_claims: BTreeMap<String, Value> = BTreeMap::new();

    if let Some(ref id_tok) = token_json.id_token {
        let id_claims = decode_jwt_payload(id_tok)?;
        validate_id_token_claims(
            &id_claims,
            endpoints.issuer_url.as_deref(),
            &client_id,
            &auth_state.nonce,
        )?;
        merged_claims.extend(id_claims);
    }

    if let (Some(userinfo_url), Some(access_token)) = (endpoints.userinfo_url, token_json.access_token) {
        let ui_resp = client
            .get(&userinfo_url)
            .bearer_auth(&access_token)
            .send()
            .await
            .map_err(|e| SsoError::Upstream(format!("gagal memuat userinfo: {e}")))?;

        if ui_resp.status().is_success() {
            if let Ok(ui_claims) = ui_resp.json::<BTreeMap<String, Value>>().await {
                merged_claims.extend(ui_claims);
            }
        } else if merged_claims.is_empty() {
            return Err(SsoError::Upstream(format!(
                "userinfo merespons HTTP {}",
                ui_resp.status()
            )));
        }
    }

    let subject = claim_str(&merged_claims, &["sub"])
        .ok_or_else(|| SsoError::InvalidIdentity("klaim 'sub' tidak ditemukan pada profil SSO".to_owned()))?;

    let claim_nip = cfg.claim_nip.trim();
    let claim_nik = cfg.claim_nik.trim();
    let claim_phone = cfg.claim_phone.trim();
    let claim_instansi = cfg.claim_instansi.trim();

    let nip = claim_str(&merged_claims, &[claim_nip, "nip"]);
    let nik = claim_str(&merged_claims, &[claim_nik, "nik"]);
    let phone = claim_str(&merged_claims, &[claim_phone, "phone_number", "phone", "no_hp"]);
    let origin_instansi = claim_str(&merged_claims, &[claim_instansi, "instansi", "organization", "opd"]);
    let email = claim_str(&merged_claims, &["email"]).map(|e| e.to_lowercase());
    let full_name = claim_str(&merged_claims, &["name", "full_name", "preferred_username"]);

    Ok(SsoIdentity {
        subject,
        email,
        nip,
        full_name,
        phone,
        nik,
        origin_instansi,
    })
}

pub async fn store_guest_autofill_ticket(identity: &SsoIdentity) -> Result<String, SsoError> {
    let payload = SsoGuestAutofillPayload {
        visitor_name: identity.full_name.clone(),
        visitor_email: identity.email.clone(),
        visitor_phone: identity.phone.clone(),
        visitor_origin: identity.origin_instansi.clone(),
        id_doc_type: identity.nik.as_ref().map(|_| "ktp".to_owned()),
        id_doc_number: identity.nik.clone(),
    };

    let json_str =
        serde_json::to_string(&payload).map_err(|e| SsoError::Upstream(format!("gagal serialize autofill: {e}")))?;
    let cipher = PiiCipher::from_config().map_err(|e| SsoError::Upstream(format!("PII cipher gagal: {e}")))?;
    let encrypted = cipher
        .encrypt_str(&json_str)
        .map_err(|e| SsoError::Upstream(format!("enkripsi autofill gagal: {e}")))?;
    let encoded = BASE64_STANDARD.encode(encrypted);

    let ticket = generate_random_urlsafe(24)?;
    cache::put(&format!("sso:bp:autofill:{ticket}"), &encoded, 5.minutes())
        .await
        .map_err(|e| SsoError::Upstream(format!("gagal menyimpan tiket autofill: {e}")))?;

    Ok(ticket)
}

pub async fn consume_guest_autofill_ticket(ticket: &str) -> Result<Option<SsoGuestAutofillPayload>, SsoError> {
    let clean = ticket.trim();
    if clean.is_empty() {
        return Ok(None);
    }
    let key = format!("sso:bp:autofill:{clean}");
    let Some(encoded) = cache::pull::<String>(&key)
        .await
        .map_err(|e| SsoError::Upstream(format!("gagal membaca tiket autofill: {e}")))?
    else {
        return Ok(None);
    };

    let blob = BASE64_STANDARD
        .decode(encoded)
        .map_err(|_| SsoError::InvalidIdentity("tiket autofill rusak".to_owned()))?;
    let cipher = PiiCipher::from_config().map_err(|e| SsoError::Upstream(format!("PII cipher gagal: {e}")))?;
    let json_str = cipher
        .decrypt_str(&blob)
        .map_err(|_| SsoError::InvalidIdentity("dekripsi tiket autofill gagal".to_owned()))?;
    let payload: SsoGuestAutofillPayload = serde_json::from_str(&json_str)
        .map_err(|_| SsoError::InvalidIdentity("format payload autofill tidak valid".to_owned()))?;
    Ok(Some(payload))
}
