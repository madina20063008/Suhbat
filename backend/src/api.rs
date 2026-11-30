//! HTTP endpoints: login, profile and chats.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use axum::extract::{FromRequestParts, Path, Query, State};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};
use axum::{Json, Router, routing};
use serde::Deserialize;
use shared::{
    ApiError, ChatSummary, ErrorCode, Message, RESEND_SECONDS, RequestCode, RequestCodeResponse,
    ServerMsg, StartChat, UpdateProfile, User, VerifyCode, VerifyResponse, phone,
};

use crate::codes::CodeStore;
use crate::db::{Db, UserRow};
use crate::hub::Hub;

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Db>,
    pub hub: Arc<Hub>,
    pub codes: Arc<Mutex<CodeStore>>,
    /// Without an SMS gateway, the code is returned to the client so the demo can be used.
    pub demo_mode: bool,
}

impl AppState {
    pub fn public_user(&self, row: &UserRow) -> User {
        row.to_user(self.hub.is_online(row.id))
    }
}

// ───────────── Errors ─────────────

pub struct AppError(StatusCode, ErrorCode);

impl AppError {
    pub fn new(code: ErrorCode) -> Self {
        let status = match code {
            ErrorCode::InvalidPhone | ErrorCode::InvalidInput | ErrorCode::OwnNumber => {
                StatusCode::BAD_REQUEST
            }
            ErrorCode::WrongCode | ErrorCode::CodeExpired | ErrorCode::Unauthorized => {
                StatusCode::UNAUTHORIZED
            }
            ErrorCode::TooManyRequests | ErrorCode::TooManyAttempts => StatusCode::TOO_MANY_REQUESTS,
            ErrorCode::NotFound => StatusCode::NOT_FOUND,
            ErrorCode::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        };
        AppError(status, code)
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        // Details go to the server log only, never to the client.
        tracing::error!("database error: {e}");
        AppError::new(ErrorCode::Internal)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        (self.0, Json(ApiError { code: self.1 })).into_response()
    }
}

type ApiResult<T> = Result<Json<T>, AppError>;

// ───────────── Authentication ─────────────

/// The logged-in user, taken from the `Authorization: Bearer <token>` header.
pub struct AuthUser {
    pub row: UserRow,
    pub token: String,
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let token = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .ok_or(AppError::new(ErrorCode::Unauthorized))?
            .to_string();
        let row = state.db.user_by_token(&token)?.ok_or(AppError::new(ErrorCode::Unauthorized))?;
        Ok(AuthUser { row, token })
    }
}

// ───────────── Handlers ─────────────

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/auth/request-code", routing::post(request_code))
        .route("/api/auth/verify", routing::post(verify))
        .route("/api/auth/logout", routing::post(logout))
        .route("/api/me", routing::get(me).put(update_me))
        .route("/api/chats", routing::get(list_chats).post(start_chat))
        .route("/api/chats/{id}", routing::delete(delete_chat))
        .route("/api/chats/{id}/messages", routing::get(chat_messages))
}

fn valid_phone(input: &str) -> Result<String, AppError> {
    let digits = phone::normalize(input);
    if phone::is_valid(&digits) { Ok(digits) } else { Err(AppError::new(ErrorCode::InvalidPhone)) }
}

async fn request_code(
    State(st): State<AppState>,
    Json(req): Json<RequestCode>,
) -> ApiResult<RequestCodeResponse> {
    let phone = valid_phone(&req.phone)?;
    let code = st
        .codes
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .issue(&phone, Instant::now())
        .map_err(AppError::new)?;
    // Stand-in for an SMS gateway.
    tracing::info!("📩 SMS to {}: your Suhbat code is {code}", phone::format_international(&phone));
    Ok(Json(RequestCodeResponse {
        resend_after: RESEND_SECONDS,
        demo_code: st.demo_mode.then_some(code),
    }))
}

async fn verify(State(st): State<AppState>, Json(req): Json<VerifyCode>) -> ApiResult<VerifyResponse> {
    let phone = valid_phone(&req.phone)?;
    st.codes
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .verify(&phone, req.code.trim(), Instant::now())
        .map_err(AppError::new)?;
    let row = st.db.user_for_login(&phone)?;
    let token = st.db.create_session(row.id)?;
    tracing::info!("user {} logged in", row.id);
    Ok(Json(VerifyResponse { token, needs_name: row.name.is_none(), user: st.public_user(&row) }))
}

async fn logout(State(st): State<AppState>, auth: AuthUser) -> Result<StatusCode, AppError> {
    st.db.delete_session(&auth.token)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn me(State(st): State<AppState>, auth: AuthUser) -> ApiResult<User> {
    Ok(Json(st.public_user(&auth.row)))
}

async fn update_me(
    State(st): State<AppState>,
    auth: AuthUser,
    Json(req): Json<UpdateProfile>,
) -> ApiResult<User> {
    let name = shared::clean_name(&req.name).ok_or(AppError::new(ErrorCode::InvalidInput))?;
    st.db.set_name(auth.row.id, &name)?;
    let row = UserRow { name: Some(name), ..auth.row };
    Ok(Json(st.public_user(&row)))
}

async fn list_chats(State(st): State<AppState>, auth: AuthUser) -> ApiResult<Vec<ChatSummary>> {
    Ok(Json(st.db.chat_summaries(auth.row.id, |id| st.hub.is_online(id))?))
}

async fn chat_messages(
    State(st): State<AppState>,
    auth: AuthUser,
    Path(chat_id): Path<i64>,
) -> ApiResult<Vec<Message>> {
    // Only members may read a chat. Strangers get "not found", which
    // doesn't even reveal that the chat exists.
    st.db.chat_peer(chat_id, auth.row.id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    Ok(Json(st.db.messages(chat_id, auth.row.id, 500)?))
}

#[derive(Deserialize)]
struct DeleteChatQuery {
    /// false: only hide it for me. true: delete it for both people.
    #[serde(default)]
    for_everyone: bool,
}

async fn delete_chat(
    State(st): State<AppState>,
    auth: AuthUser,
    Path(chat_id): Path<i64>,
    Query(q): Query<DeleteChatQuery>,
) -> Result<StatusCode, AppError> {
    let me = auth.row.id;
    let peer = st.db.chat_peer(chat_id, me)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    let event = ServerMsg::ChatDeleted { chat_id };
    if q.for_everyone {
        st.db.delete_chat(chat_id)?;
        st.hub.send_all(&[me, peer], &event);
    } else {
        st.db.clear_for_user(chat_id, me)?;
        // Only my other tabs need to know.
        st.hub.send(me, &event);
    }
    tracing::info!("user {me} deleted chat {chat_id} (for everyone: {})", q.for_everyone);
    Ok(StatusCode::NO_CONTENT)
}

async fn start_chat(
    State(st): State<AppState>,
    auth: AuthUser,
    Json(req): Json<StartChat>,
) -> ApiResult<ChatSummary> {
    let phone = valid_phone(&req.phone)?;
    if phone == auth.row.phone {
        return Err(AppError::new(ErrorCode::OwnNumber));
    }
    let peer = st.db.user_by_phone(&phone)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    let chat_id = st.db.direct_chat(auth.row.id, peer.id)?;
    let summary = st
        .db
        .chat_summary(chat_id, auth.row.id, |id| st.hub.is_online(id))?
        .ok_or(AppError::new(ErrorCode::Internal))?;
    Ok(Json(summary))
}
