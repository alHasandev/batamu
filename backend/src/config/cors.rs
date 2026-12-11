use laravel::config::cors::{Allowed, Cors};
use laravel::config::{self, Env};
use laravel::time::ToSpan;

#[config::section]
fn cors(env: &Env) -> Cors {
    let mut origins = vec![
        "http://localhost:3000".to_owned(),
        "http://127.0.0.1:3000".to_owned(),
        "http://localhost:8080".to_owned(),
        "http://127.0.0.1:8080".to_owned(),
        "http://localhost:8790".to_owned(),
        "http://127.0.0.1:8790".to_owned(),
    ];

    for key in ["FRONTEND_ORIGIN", "APP_URL"] {
        if let Some(raw) = env.get::<String>(key) {
            let normalized = raw.trim().trim_end_matches('/').to_owned();
            if !normalized.is_empty() && !origins.contains(&normalized) {
                origins.push(normalized);
            }
        }
    }

    if let Some(extra) = env.get::<String>("CORS_ALLOWED_ORIGINS") {
        for raw in extra.split(',') {
            let normalized = raw.trim().trim_end_matches('/').to_owned();
            if !normalized.is_empty() && !origins.contains(&normalized) {
                origins.push(normalized);
            }
        }
    }

    Cors {
        paths: vec!["api/*".to_owned(), "up".to_owned()],
        methods: Allowed::Any,
        origins: Allowed::only(origins),
        origin_patterns: Vec::new(),
        headers: Allowed::Any,
        exposed_headers: Vec::new(),
        max_age: Some(600.seconds().into()),
        credentials: true,
    }
}
