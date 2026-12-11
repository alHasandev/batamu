use laravel::auth::Auth;
use laravel::http::Redirect;
use laravel::model::update;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{InvalidInput, ValidRequest};
use serde::Serialize;
use serde_json::json;
use url::Url;

use crate::actions::audit::{AuditEntry, record_audit_log};
use crate::config::services::SsoBanjarmasinPintar;
use crate::models::{User, UserRole};
use crate::services::sso::{
    SSO_PROVIDER_BANJARMASIN_PINTAR, SsoError, SsoFlow, build_authorization_redirect_url, consume_auth_state,
    consume_guest_autofill_ticket, exchange_code_and_fetch_identity, is_sso_ready, resolve_frontend_base_url,
    store_guest_autofill_ticket,
};

#[derive(Serialize)]
pub struct SsoProviderStatus {
    pub enabled: bool,
    pub provider_name: String,
    pub guest_autofill_enabled: bool,
    pub staff_redirect_url: &'static str,
    pub guest_autofill_redirect_url: &'static str,
}

#[derive(Serialize)]
pub struct SsoProvidersResponse {
    pub banjarmasin_pintar: SsoProviderStatus,
}

#[laravel::query]
pub struct SsoRedirectQuery {
    pub flow: Option<String>,
    pub return_to: Option<String>,
    pub native_redirect: Option<String>,
    pub mode: Option<String>,
}

#[laravel::query]
pub struct SsoCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct ConsumeAutofillInput {
    #[validate(required, max_length(256))]
    pub ticket: String,
}

fn default_panel_path_for_user(user: &User) -> &'static str {
    match user.role {
        UserRole::SuperAdmin => "/induk",
        UserRole::Executive => {
            if user.agency_id.is_some() {
                "/admin"
            } else {
                "/induk"
            }
        }
        UserRole::AgencyAdmin => "/admin",
        UserRole::ApproverHost => "/persetujuan",
        UserRole::Receptionist => "/resepsionis",
    }
}

fn build_client_redirect_url(
    frontend_base: &str,
    native_redirect: Option<&str>,
    path: &str,
    extra_query: &[(&str, &str)],
) -> String {
    if let Some(native_base) = native_redirect
        && let Ok(mut parsed) = Url::parse(native_base)
    {
        {
            let mut pairs = parsed.query_pairs_mut();
            if !path.is_empty() && path != "/" {
                pairs.append_pair("route", path);
            }
            for (k, v) in extra_query {
                pairs.append_pair(k, v);
            }
        }
        return parsed.to_string();
    }

    let clean_path = if path.starts_with('/') { path } else { "/masuk" };
    let candidate = format!("{}{clean_path}", frontend_base.trim_end_matches('/'));
    if let Ok(mut parsed) = Url::parse(&candidate) {
        if !extra_query.is_empty() {
            let mut pairs = parsed.query_pairs_mut();
            for (k, v) in extra_query {
                pairs.append_pair(k, v);
            }
        }
        return parsed.to_string();
    }
    candidate
}

fn map_sso_error_to_http(err: SsoError) -> laravel::Error {
    match err {
        SsoError::Disabled | SsoError::Misconfigured(_) => laravel::abort_with(503, err.to_string()),
        SsoError::InvalidRequest(msg) => InvalidInput::new().with("flow", msg).into(),
        SsoError::InvalidState => laravel::abort_with(400, err.to_string()),
        SsoError::Upstream(msg) | SsoError::InvalidIdentity(msg) => laravel::abort_with(502, msg),
    }
}

pub async fn providers() -> Json<SsoProvidersResponse> {
    let config = laravel::config();
    let cfg = config.section::<SsoBanjarmasinPintar>();
    let ready = is_sso_ready(cfg);
    Json(SsoProvidersResponse {
        banjarmasin_pintar: SsoProviderStatus {
            enabled: ready,
            provider_name: cfg.provider_name.clone(),
            guest_autofill_enabled: ready && cfg.allow_guest_autofill,
            staff_redirect_url: "/api/v1/auth/sso/banjarmasin-pintar/redirect?flow=staff_login",
            guest_autofill_redirect_url: "/api/v1/auth/sso/banjarmasin-pintar/redirect?flow=guest_autofill",
        },
    })
}

pub async fn redirect(Query(query): Query<SsoRedirectQuery>, request: Request) -> laravel::Result<Response> {
    rate_limit::attempt(&format!("sso_redirect:{}", request.ip()), Limit::per_minute(30)).await??;

    let Some(flow) = SsoFlow::parse_query(query.flow.as_deref()) else {
        return Err(InvalidInput::new()
            .with("flow", "Parameter flow harus 'staff_login' atau 'guest_autofill'.")
            .into());
    };

    let config = laravel::config();
    let cfg = config.section::<SsoBanjarmasinPintar>();
    let authorize_url =
        build_authorization_redirect_url(cfg, flow, query.return_to.as_deref(), query.native_redirect.as_deref())
            .await
            .map_err(map_sso_error_to_http)?;

    if query.mode.as_deref() == Some("json") {
        Ok(Json(json!({ "authorize_url": authorize_url })).into_response())
    } else {
        Ok(Redirect::to(authorize_url).into_response())
    }
}

async fn find_staff_user_for_sso(
    subject: &str,
    nip: Option<&str>,
    email: Option<&str>,
) -> laravel::Result<Option<User>> {
    if let Some(by_sub) = User::query()
        .filter(
            User::sso_provider.eq(Some(SSO_PROVIDER_BANJARMASIN_PINTAR.to_owned()))
                & User::sso_subject.eq(Some(subject.to_owned())),
        )
        .first()
        .await?
    {
        return Ok(Some(by_sub));
    }

    if let Some(clean_nip) = nip.map(str::trim).filter(|s| !s.is_empty())
        && let Some(by_nip) = User::query()
            .filter(User::nip.eq(Some(clean_nip.to_owned())))
            .first()
            .await?
    {
        return Ok(Some(by_nip));
    }

    if let Some(clean_email) = email.map(str::trim).filter(|s| !s.is_empty())
        && let Some(by_email) = User::query()
            .filter(User::email.eq(clean_email.to_lowercase()))
            .first()
            .await?
    {
        return Ok(Some(by_email));
    }

    Ok(None)
}

pub async fn callback(
    auth: Auth<User>,
    Query(query): Query<SsoCallbackQuery>,
    request: Request,
) -> laravel::Result<Response> {
    rate_limit::attempt(&format!("sso_callback:{}", request.ip()), Limit::per_minute(30)).await??;

    let config = laravel::config();
    let cfg = config.section::<SsoBanjarmasinPintar>();
    let frontend_base = resolve_frontend_base_url(cfg);

    if let Some(ref oauth_err) = query.error {
        let maybe_state = if let Some(ref st) = query.state {
            consume_auth_state(st).await.ok()
        } else {
            None
        };
        let (path, native_ref) = match maybe_state {
            Some(ref st) => (st.return_to.as_str(), st.native_redirect.as_deref()),
            None => ("/masuk", None),
        };
        tracing::warn!(%oauth_err, desc = ?query.error_description, "SSO Banjarmasin Pintar callback error");
        let target = build_client_redirect_url(&frontend_base, native_ref, path, &[("sso_error", "dibatalkan")]);
        return Ok(Redirect::to(target).into_response());
    }

    let Some(ref raw_state) = query.state else {
        let target = build_client_redirect_url(&frontend_base, None, "/masuk", &[("sso_error", "state_tidak_valid")]);
        return Ok(Redirect::to(target).into_response());
    };

    let auth_state = match consume_auth_state(raw_state).await {
        Ok(st) => st,
        Err(_) => {
            let target =
                build_client_redirect_url(&frontend_base, None, "/masuk", &[("sso_error", "state_tidak_valid")]);
            return Ok(Redirect::to(target).into_response());
        }
    };

    let native_ref = auth_state.native_redirect.as_deref();
    let Some(ref code) = query.code else {
        let target = build_client_redirect_url(
            &frontend_base,
            native_ref,
            &auth_state.return_to,
            &[("sso_error", "kode_otorisasi_kosong")],
        );
        return Ok(Redirect::to(target).into_response());
    };

    let identity = match exchange_code_and_fetch_identity(cfg, code, &auth_state).await {
        Ok(id) => id,
        Err(err) => {
            tracing::warn!(%err, "SSO Banjarmasin Pintar token exchange/userinfo gagal");
            let target = build_client_redirect_url(
                &frontend_base,
                native_ref,
                &auth_state.return_to,
                &[("sso_error", "gagal_verifikasi")],
            );
            return Ok(Redirect::to(target).into_response());
        }
    };

    match auth_state.flow {
        SsoFlow::StaffLogin => {
            let Some(mut user) =
                find_staff_user_for_sso(&identity.subject, identity.nip.as_deref(), identity.email.as_deref()).await?
            else {
                record_audit_log(AuditEntry::from_request(
                    Some(&request),
                    None,
                    None,
                    "auth.sso_unmatched",
                    "user",
                    None,
                    json!({
                        "provider": SSO_PROVIDER_BANJARMASIN_PINTAR,
                        "subject": identity.subject,
                        "nip": identity.nip,
                        "email": identity.email,
                    }),
                ))
                .await?;
                let target = build_client_redirect_url(
                    &frontend_base,
                    native_ref,
                    "/masuk",
                    &[("sso_error", "akun_tidak_terdaftar")],
                );
                return Ok(Redirect::to(target).into_response());
            };

            if let Some(ref existing_sub) = user.sso_subject
                && existing_sub != &identity.subject
            {
                record_audit_log(AuditEntry::from_request(
                    Some(&request),
                    user.agency_id,
                    Some(user.id),
                    "auth.sso_link_conflict",
                    "user",
                    Some(user.id),
                    json!({
                        "provider": SSO_PROVIDER_BANJARMASIN_PINTAR,
                        "subject": identity.subject,
                    }),
                ))
                .await?;
                let target =
                    build_client_redirect_url(&frontend_base, native_ref, "/masuk", &[("sso_error", "konflik_tautan")]);
                return Ok(Redirect::to(target).into_response());
            }

            if !user.is_active {
                record_audit_log(AuditEntry::from_request(
                    Some(&request),
                    user.agency_id,
                    Some(user.id),
                    "auth.sso_blocked_inactive",
                    "user",
                    Some(user.id),
                    json!({ "provider": SSO_PROVIDER_BANJARMASIN_PINTAR }),
                ))
                .await?;
                let target =
                    build_client_redirect_url(&frontend_base, native_ref, "/masuk", &[("sso_error", "akun_nonaktif")]);
                return Ok(Redirect::to(target).into_response());
            }

            if user.sso_subject.is_none() {
                let now = laravel::now().timestamp();
                update!(user {
                    sso_provider: Some(SSO_PROVIDER_BANJARMASIN_PINTAR.to_owned()),
                    sso_subject: Some(identity.subject.clone()),
                    sso_linked_at: Some(now),
                })
                .await?;
            }

            auth.login(&user).await?;

            record_audit_log(AuditEntry::from_request(
                Some(&request),
                user.agency_id,
                Some(user.id),
                "auth.sso_login",
                "user",
                Some(user.id),
                json!({
                    "provider": SSO_PROVIDER_BANJARMASIN_PINTAR,
                    "role": user.role,
                }),
            ))
            .await?;

            let dest_path = if auth_state.return_to == "/masuk" || auth_state.return_to == "/login" {
                default_panel_path_for_user(&user)
            } else {
                auth_state.return_to.as_str()
            };
            let target = build_client_redirect_url(&frontend_base, native_ref, dest_path, &[]);
            Ok(Redirect::to(target).into_response())
        }
        SsoFlow::GuestAutofill => {
            if !cfg.allow_guest_autofill {
                let target = build_client_redirect_url(
                    &frontend_base,
                    native_ref,
                    &auth_state.return_to,
                    &[("sso_error", "autofill_nonaktif")],
                );
                return Ok(Redirect::to(target).into_response());
            }

            let ticket = store_guest_autofill_ticket(&identity)
                .await
                .map_err(map_sso_error_to_http)?;
            let target = build_client_redirect_url(
                &frontend_base,
                native_ref,
                &auth_state.return_to,
                &[("sso_autofill", &ticket)],
            );
            Ok(Redirect::to(target).into_response())
        }
    }
}

pub async fn consume_autofill(input: ValidRequest<ConsumeAutofillInput>) -> laravel::Result<Json<serde_json::Value>> {
    rate_limit::attempt(
        &format!("public_sso_autofill:{}", input.request().ip()),
        Limit::per_minute(30),
    )
    .await??;

    let Some(payload) = consume_guest_autofill_ticket(&input.ticket)
        .await
        .map_err(map_sso_error_to_http)?
    else {
        laravel::abort!(404, "Tiket isi otomatis SSO tidak ditemukan atau sudah kedaluwarsa.");
    };

    Ok(Json(json!({ "data": payload })))
}
