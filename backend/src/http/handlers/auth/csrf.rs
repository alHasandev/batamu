use laravel::prelude::*;
use laravel::session::csrf_token;
use serde::Serialize;

#[derive(Serialize)]
pub struct CsrfTokenResponse {
    pub csrf_token: String,
}

pub async fn show() -> laravel::Result<Json<CsrfTokenResponse>> {
    Ok(Json(CsrfTokenResponse {
        csrf_token: csrf_token()?,
    }))
}
