//! Password login, cookie sessions, and the current-user extractor.

use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use axum::extract::{FromRequestParts, State};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum_extra::extract::CookieJar;
use axum_extra::extract::cookie::{Cookie, SameSite};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hearth_core::UserId;

use crate::api::{CreateUserRequest, LoginRequest, Me};
use crate::error::{ApiResult, AppError};
use crate::extract::Json;
use crate::state::AppState;

const COOKIE: &str = "hearth_session";
const SESSION_DAYS: i64 = 30;

/// The logged-in user. Rejects with `unauthenticated`, or `setup_required` when no user exists yet.
pub(crate) struct CurrentUser(pub UserId);

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<CurrentUser, AppError> {
        let jar = CookieJar::from_headers(&parts.headers);
        if let Some(cookie) = jar.get(COOKIE) {
            let user: Option<i64> = sqlx::query_scalar(
                "SELECT user_id FROM sessions WHERE token = ? AND expires_at > ?",
            )
            .bind(cookie.value())
            .bind(chrono::Utc::now().timestamp())
            .fetch_optional(&state.db)
            .await?;
            if let Some(id) = user {
                return Ok(CurrentUser(UserId(id)));
            }
        }
        let any_user: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users)")
            .fetch_one(&state.db)
            .await?;
        Err(if any_user {
            AppError::Unauthenticated
        } else {
            AppError::SetupRequired
        })
    }
}

async fn hash_password(password: String) -> ApiResult<String> {
    tokio::task::spawn_blocking(move || {
        let salt = SaltString::encode_b64(&rand::random::<[u8; 16]>())
            .map_err(|e| anyhow::anyhow!("salt: {e}"))?;
        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|h| h.to_string())
            .map_err(|e| anyhow::anyhow!("hashing password: {e}"))
    })
    .await
    .map_err(anyhow::Error::from)?
    .map_err(AppError::Internal)
}

async fn verify_password(password: String, hash: String) -> ApiResult<bool> {
    tokio::task::spawn_blocking(move || {
        let parsed = PasswordHash::new(&hash).map_err(|e| anyhow::anyhow!("stored hash: {e}"))?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok())
    })
    .await
    .map_err(anyhow::Error::from)?
    .map_err(AppError::Internal)
}

async fn load_me(state: &AppState, id: UserId) -> ApiResult<Me> {
    let (id, name, email): (i64, String, String) =
        sqlx::query_as("SELECT id, name, email FROM users WHERE id = ?")
            .bind(id.0)
            .fetch_optional(&state.db)
            .await?
            .ok_or(AppError::NotFound("user"))?;
    Ok(Me {
        id: UserId(id),
        name,
        email,
    })
}

/// `POST /api/auth/login`.
pub(crate) async fn login(
    State(state): State<AppState>,
    jar: CookieJar,
    Json(req): Json<LoginRequest>,
) -> ApiResult<(CookieJar, axum::Json<Me>)> {
    let row: Option<(i64, String)> =
        sqlx::query_as("SELECT id, password_hash FROM users WHERE email = ?")
            .bind(req.email.trim())
            .fetch_optional(&state.db)
            .await?;
    let Some((id, hash)) = row else {
        return Err(AppError::InvalidCredentials);
    };
    if !verify_password(req.password, hash).await? {
        return Err(AppError::InvalidCredentials);
    }
    let now = chrono::Utc::now().timestamp();
    sqlx::query("DELETE FROM sessions WHERE expires_at <= ?")
        .bind(now)
        .execute(&state.db)
        .await?;
    let token = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
    sqlx::query("INSERT INTO sessions (token, user_id, expires_at) VALUES (?, ?, ?)")
        .bind(&token)
        .bind(id)
        .bind(now + SESSION_DAYS * 86_400)
        .execute(&state.db)
        .await?;
    let cookie = Cookie::build((COOKIE, token))
        .http_only(true)
        .same_site(SameSite::Lax)
        .path("/")
        .max_age(time::Duration::days(SESSION_DAYS));
    Ok((
        jar.add(cookie),
        axum::Json(load_me(&state, UserId(id)).await?),
    ))
}

/// `POST /api/auth/logout`. Succeeds without a session too.
pub(crate) async fn logout(
    State(state): State<AppState>,
    jar: CookieJar,
) -> ApiResult<(CookieJar, StatusCode)> {
    if let Some(cookie) = jar.get(COOKIE) {
        sqlx::query("DELETE FROM sessions WHERE token = ?")
            .bind(cookie.value())
            .execute(&state.db)
            .await?;
    }
    Ok((
        jar.remove(Cookie::build(COOKIE).path("/")),
        StatusCode::NO_CONTENT,
    ))
}

/// `GET /api/me`.
pub(crate) async fn me(
    State(state): State<AppState>,
    CurrentUser(id): CurrentUser,
) -> ApiResult<axum::Json<Me>> {
    Ok(axum::Json(load_me(&state, id).await?))
}

/// `GET /api/users`: every household member.
pub(crate) async fn list_users(
    State(state): State<AppState>,
    _: CurrentUser,
) -> ApiResult<axum::Json<Vec<Me>>> {
    let rows: Vec<(i64, String, String)> =
        sqlx::query_as("SELECT id, name, email FROM users ORDER BY id")
            .fetch_all(&state.db)
            .await?;
    Ok(axum::Json(
        rows.into_iter()
            .map(|(id, name, email)| Me {
                id: UserId(id),
                name,
                email,
            })
            .collect(),
    ))
}

/// `POST /api/users`. Open while the household has no users; afterwards a logged-in
/// user adds the other member.
pub(crate) async fn create_user(
    State(state): State<AppState>,
    current: Result<CurrentUser, AppError>,
    Json(req): Json<CreateUserRequest>,
) -> ApiResult<(StatusCode, axum::Json<Me>)> {
    let name = req.name.trim();
    let email = req.email.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("name must not be empty".into()));
    }
    if !email.contains('@') {
        return Err(AppError::BadRequest("email must contain @".into()));
    }
    if req.password.chars().count() < 8 {
        return Err(AppError::BadRequest(
            "password must be at least 8 characters".into(),
        ));
    }
    let logged_in = match current {
        Ok(_) => true,
        Err(AppError::Unauthenticated | AppError::SetupRequired) => false,
        Err(other) => return Err(other),
    };
    let hash = hash_password(req.password).await?;
    // One statement, so two first-run requests cannot both create an unauthenticated user.
    let inserted: Option<i64> = sqlx::query_scalar(
        "INSERT INTO users (name, email, password_hash) SELECT ?, ?, ? \
         WHERE ? OR NOT EXISTS (SELECT 1 FROM users) RETURNING id",
    )
    .bind(name)
    .bind(email)
    .bind(hash)
    .bind(logged_in)
    .fetch_optional(&state.db)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(db) if db.is_unique_violation() => {
            AppError::Conflict("email already registered".into())
        }
        other => other.into(),
    })?;
    let id = inserted.ok_or(AppError::Unauthenticated)?;
    Ok((
        StatusCode::CREATED,
        axum::Json(load_me(&state, UserId(id)).await?),
    ))
}
