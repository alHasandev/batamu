use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use app::models::{Agency, AuditLog, Department, User};
use app::services::sso::{pkce_challenge_s256, sanitize_native_redirect, sanitize_return_to};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::Application;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

#[derive(Clone)]
struct MockOidcScenario {
    issuer: String,
    client_id: String,
    expected_code_challenge: Arc<Mutex<Option<String>>>,
    expected_nonce: Arc<Mutex<Option<String>>>,
    userinfo_claims: Arc<Mutex<Value>>,
}

async fn read_http_request(socket: &mut tokio::net::TcpStream) -> (String, String, String) {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 2048];
    let mut header_end = None;
    let mut content_length = 0usize;

    loop {
        let n = socket.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if header_end.is_none()
            && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
        {
            header_end = Some(pos + 4);
            let header_str = String::from_utf8_lossy(&buf[..pos + 4]);
            for line in header_str.lines() {
                if let Some((k, v)) = line.split_once(':')
                    && k.trim().eq_ignore_ascii_case("content-length")
                {
                    content_length = v.trim().parse().unwrap_or(0);
                }
            }
        }
        if let Some(end) = header_end
            && buf.len() >= end + content_length
        {
            break;
        }
    }

    let split = header_end.unwrap_or(buf.len());
    let headers = String::from_utf8_lossy(&buf[..split]).into_owned();
    let body = String::from_utf8_lossy(&buf[split..]).into_owned();
    let first_line = headers.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_owned();
    let path = parts.next().unwrap_or("").to_owned();
    (method, path, body)
}

async fn spawn_mock_oidc_server(
    client_id: &str,
    initial_claims: Value,
) -> (MockOidcScenario, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind oidc port");
    let port = listener.local_addr().expect("local addr").port();
    let issuer = format!("http://127.0.0.1:{port}");

    let scenario = MockOidcScenario {
        issuer: issuer.clone(),
        client_id: client_id.to_owned(),
        expected_code_challenge: Arc::new(Mutex::new(None)),
        expected_nonce: Arc::new(Mutex::new(None)),
        userinfo_claims: Arc::new(Mutex::new(initial_claims)),
    };

    let srv = scenario.clone();
    let handle = tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let srv = srv.clone();
            tokio::spawn(async move {
                let (method, path, body) = read_http_request(&mut socket).await;
                let (status_line, resp_body) = match (method.as_str(), path.as_str()) {
                    ("GET", "/.well-known/openid-configuration") => (
                        "200 OK",
                        json!({
                            "issuer": srv.issuer,
                            "authorization_endpoint": format!("{}/oauth/authorize", srv.issuer),
                            "token_endpoint": format!("{}/oauth/token", srv.issuer),
                            "userinfo_endpoint": format!("{}/oauth/userinfo", srv.issuer),
                        })
                        .to_string(),
                    ),
                    ("POST", "/oauth/token") => {
                        let params: HashMap<String, String> = url::form_urlencoded::parse(body.as_bytes())
                            .map(|(k, v)| (k.into_owned(), v.into_owned()))
                            .collect();
                        let verifier = params.get("code_verifier").cloned().unwrap_or_default();
                        let expected_challenge = srv.expected_code_challenge.lock().unwrap().clone();
                        let pkce_ok = expected_challenge
                            .as_deref()
                            .is_none_or(|exp| pkce_challenge_s256(&verifier) == exp);

                        if !pkce_ok || params.get("code").map(String::as_str) != Some("auth-code-valid") {
                            ("400 Bad Request", json!({ "error": "invalid_grant" }).to_string())
                        } else {
                            let claims = srv.userinfo_claims.lock().unwrap().clone();
                            let nonce = srv.expected_nonce.lock().unwrap().clone().unwrap_or_default();
                            let exp = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap()
                                .as_secs() as i64
                                + 300;
                            let id_payload = json!({
                                "iss": srv.issuer,
                                "aud": srv.client_id,
                                "sub": claims["sub"],
                                "exp": exp,
                                "nonce": nonce,
                            });
                            let h = URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256","typ":"JWT"}"#);
                            let p = URL_SAFE_NO_PAD.encode(id_payload.to_string().as_bytes());
                            let s = URL_SAFE_NO_PAD.encode(b"mock-sig");
                            let id_token = format!("{h}.{p}.{s}");
                            (
                                "200 OK",
                                json!({
                                    "access_token": "mock-access-token",
                                    "token_type": "Bearer",
                                    "id_token": id_token,
                                })
                                .to_string(),
                            )
                        }
                    }
                    ("GET", "/oauth/userinfo") => {
                        let claims = srv.userinfo_claims.lock().unwrap().clone();
                        ("200 OK", claims.to_string())
                    }
                    _ => ("404 Not Found", json!({ "error": "not_found" }).to_string()),
                };

                let response = format!(
                    "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.flush().await;
            });
        }
    });

    (scenario, handle)
}

fn build_sso_app(issuer: &str) -> Application {
    app::testing::configure()
        .with_envs([
            ("APP_URL", "http://localhost:8000"),
            ("FRONTEND_ORIGIN", "http://localhost:8080"),
            ("SSO_BP_ENABLED", "true"),
            ("SSO_BP_PROVIDER_NAME", "Banjarmasin Pintar"),
            ("SSO_BP_ISSUER_URL", issuer),
            ("SSO_BP_CLIENT_ID", "portal-tamu-client"),
            ("SSO_BP_CLIENT_SECRET", "secret-bp-test"),
            ("SSO_BP_ALLOW_GUEST_AUTOFILL", "true"),
        ])
        .create()
}

#[test]
fn sso_url_sanitizers_block_open_redirects() {
    assert_eq!(sanitize_return_to(Some("/opd/diskominfo"), "/"), "/opd/diskominfo");
    assert_eq!(sanitize_return_to(Some("//evil.example.com"), "/masuk"), "/masuk");
    assert_eq!(sanitize_return_to(Some("https://evil.example.com"), "/masuk"), "/masuk");
    assert_eq!(
        sanitize_native_redirect(Some("portaltamu://sso-callback")),
        Some("portaltamu://sso-callback".to_owned())
    );
    assert_eq!(sanitize_native_redirect(Some("https://evil.example.com")), None);
}

#[tokio::test]
async fn sso_staff_login_via_nip_auto_links_creates_session_and_blocks_unmatched_and_replay() -> laravel::Result<()> {
    let (scenario, server_handle) = spawn_mock_oidc_server(
        "portal-tamu-client",
        json!({
            "sub": "bp-sub-nip-001",
            "nip": "198303152009011003",
            "email": "budi.sso@diskominfo.local",
            "name": "Budi Santoso",
        }),
    )
    .await;

    let app = build_sso_app(&scenario.issuer);
    let result = app
        .scope(async || {
            let agency = Agency::factory().create().await?;
            let dept = Department::factory().for_agency(&agency).create().await?;
            let staff = create!(User::factory().approver_host(&agency) {
                department_id: Some(dept.id),
                nip: Some("198303152009011003".to_owned()),
                email: "budi.internal@diskominfo.local".to_owned(),
            })
            .await?;

            // 1. Provider status endpoint reports enabled
            let prov = app.get("/api/v1/auth/sso/providers").await;
            prov.assert_ok();
            assert_eq!(prov.json()["banjarmasin_pintar"]["enabled"], json!(true));
            assert_eq!(prov.json()["banjarmasin_pintar"]["guest_autofill_enabled"], json!(true));

            // 2. Redirect endpoint builds OIDC authorize URL with PKCE S256
            let redir = app
                .get("/api/v1/auth/sso/banjarmasin-pintar/redirect?flow=staff_login&mode=json")
                .await;
            redir.assert_ok();
            let auth_url_str = redir.json()["authorize_url"]
                .as_str()
                .expect("authorize_url")
                .to_owned();
            let auth_url = Url::parse(&auth_url_str).expect("valid url");
            let params: HashMap<String, String> = auth_url
                .query_pairs()
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect();
            assert_eq!(params.get("code_challenge_method").map(String::as_str), Some("S256"));
            let state = params.get("state").cloned().unwrap();
            *scenario.expected_code_challenge.lock().unwrap() = params.get("code_challenge").cloned();
            *scenario.expected_nonce.lock().unwrap() = params.get("nonce").cloned();

            // 3. Callback logs in staff via NIP match, auto-links sso_subject, sets session, writes audit log
            let cb = app
                .get(format!(
                    "/api/v1/auth/sso/banjarmasin-pintar/callback?code=auth-code-valid&state={state}"
                ))
                .await;
            cb.assert_status(302);
            let location = cb.header("location").expect("redirect location").to_owned();
            assert!(
                location.starts_with("http://localhost:8080/persetujuan"),
                "unexpected redirect: {location}"
            );

            // Session cookie works on /auth/me
            let me = app.get("/api/v1/auth/me").with_cookies_from(&cb).await;
            me.assert_ok();
            assert_eq!(me.json()["user"]["id"], json!(staff.id));
            assert_eq!(me.json()["user"]["sso_provider"], json!("banjarmasin_pintar"));

            let reloaded = User::find_or_fail(staff.id).await?;
            assert_eq!(reloaded.sso_subject.as_deref(), Some("bp-sub-nip-001"));
            assert!(reloaded.sso_linked_at.is_some());

            let login_audits = AuditLog::query()
                .filter(AuditLog::action.eq("auth.sso_login") & AuditLog::actor_user_id.eq(Some(staff.id)))
                .count()
                .await?;
            assert_eq!(login_audits, 1);

            // 4. Replaying same state is rejected cleanly (redirects with sso_error=state_tidak_valid)
            let replay = app
                .get(format!(
                    "/api/v1/auth/sso/banjarmasin-pintar/callback?code=auth-code-valid&state={state}"
                ))
                .await;
            replay.assert_status(302);
            assert!(
                replay
                    .header("location")
                    .unwrap()
                    .contains("sso_error=state_tidak_valid")
            );

            // 5. Unmatched user is rejected without auto-creating an account
            *scenario.userinfo_claims.lock().unwrap() = json!({
                "sub": "bp-sub-unknown-999",
                "nip": "999999999999999999",
                "email": "unknown@warga.local",
                "name": "Warga Asing",
            });
            let redir2 = app
                .get("/api/v1/auth/sso/banjarmasin-pintar/redirect?flow=staff_login&mode=json")
                .await;
            let auth_url2 = Url::parse(redir2.json()["authorize_url"].as_str().unwrap()).unwrap();
            let params2: HashMap<String, String> = auth_url2
                .query_pairs()
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect();
            *scenario.expected_code_challenge.lock().unwrap() = params2.get("code_challenge").cloned();
            *scenario.expected_nonce.lock().unwrap() = params2.get("nonce").cloned();

            let cb2 = app
                .get(format!(
                    "/api/v1/auth/sso/banjarmasin-pintar/callback?code=auth-code-valid&state={}",
                    params2["state"]
                ))
                .await;
            cb2.assert_status(302);
            assert!(
                cb2.header("location")
                    .unwrap()
                    .contains("sso_error=akun_tidak_terdaftar")
            );
            assert!(
                User::query()
                    .filter(User::email.eq("unknown@warga.local"))
                    .first()
                    .await?
                    .is_none()
            );

            Ok::<_, laravel::Error>(())
        })
        .await;

    server_handle.abort();
    result
}

#[tokio::test]
async fn sso_guest_autofill_issues_one_time_encrypted_ticket_without_staff_session() -> laravel::Result<()> {
    let (scenario, server_handle) = spawn_mock_oidc_server(
        "portal-tamu-client",
        json!({
            "sub": "bp-warga-001",
            "email": "warga.banjarmasin@example.com",
            "name": "Ahmad Noor",
            "phone_number": "081234567890",
            "nik": "6371010101900001",
            "instansi": "Komunitas Digital Banjarmasin",
        }),
    )
    .await;

    let app = build_sso_app(&scenario.issuer);
    let result = app
        .scope(async || {
            let redir = app
                .get("/api/v1/auth/sso/banjarmasin-pintar/redirect?flow=guest_autofill&return_to=/opd/diskominfo&mode=json")
                .await;
            redir.assert_ok();
            let auth_url = Url::parse(redir.json()["authorize_url"].as_str().unwrap()).unwrap();
            let params: HashMap<String, String> = auth_url
                .query_pairs()
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect();
            *scenario.expected_code_challenge.lock().unwrap() = params.get("code_challenge").cloned();
            *scenario.expected_nonce.lock().unwrap() = params.get("nonce").cloned();

            let cb = app
                .get(format!(
                    "/api/v1/auth/sso/banjarmasin-pintar/callback?code=auth-code-valid&state={}",
                    params["state"]
                ))
                .await;
            cb.assert_status(302);
            let location = cb.header("location").expect("redirect location").to_owned();
            assert!(location.starts_with("http://localhost:8080/opd/diskominfo"));
            let cb_url = Url::parse(&location).unwrap();
            let ticket = cb_url
                .query_pairs()
                .find(|(k, _)| k == "sso_autofill")
                .map(|(_, v)| v.into_owned())
                .expect("sso_autofill ticket");

            // Must NOT create any staff session
            app.get("/api/v1/auth/me").await.assert_unauthorized();

            // Consume ticket once -> returns decrypted guest autofill data
            let consumed = app
                .post("/api/v1/public/sso/autofill-consume")
                .json(json!({ "ticket": ticket }))
                .await;
            consumed.assert_ok();
            let data = &consumed.json()["data"];
            assert_eq!(data["visitor_name"], json!("Ahmad Noor"));
            assert_eq!(data["visitor_email"], json!("warga.banjarmasin@example.com"));
            assert_eq!(data["visitor_phone"], json!("081234567890"));
            assert_eq!(data["id_doc_type"], json!("ktp"));
            assert_eq!(data["id_doc_number"], json!("6371010101900001"));
            assert_eq!(data["visitor_origin"], json!("Komunitas Digital Banjarmasin"));

            // Second consume attempt fails with 404 (one-time ticket)
            app.post("/api/v1/public/sso/autofill-consume")
                .json(json!({ "ticket": ticket }))
                .await
                .assert_not_found();

            Ok::<_, laravel::Error>(())
        })
        .await;

    server_handle.abort();
    result
}
