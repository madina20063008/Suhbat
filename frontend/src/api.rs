//! Talking to the Suhbat server: HTTP calls and the saved login token.

use gloo_net::http::{Request, RequestBuilder, Response};
use serde::Serialize;
use serde::de::DeserializeOwned;
use shared::{
    ApiError, ChatSummary, ErrorCode, Message, RequestCode, RequestCodeResponse, StartChat,
    UpdateProfile, User, VerifyCode, VerifyResponse,
};

const TOKEN_KEY: &str = "suhbat.token";

/// Server address, set at build time when the site and the server are hosted
/// separately, e.g. `SUHBAT_API=https://suhbat-api.onrender.com trunk build`.
/// Empty means "same address as the website" (local development).
const API_BASE: &str = match option_env!("SUHBAT_API") {
    Some(url) => url,
    None => "",
};

fn url(path: &str) -> String {
    format!("{}{path}", API_BASE.trim_end_matches('/'))
}

/// Why a request failed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fail {
    /// The server answered with an error code.
    Api(ErrorCode),
    /// No answer (offline, server down) or an unreadable one.
    Network,
}

pub type ApiResult<T> = Result<T, Fail>;

// ── Saved token (so a page refresh keeps you logged in) ──

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

pub fn load_token() -> Option<String> {
    storage()?.get_item(TOKEN_KEY).ok().flatten()
}

pub fn save_token(token: &str) {
    if let Some(s) = storage() {
        let _ = s.set_item(TOKEN_KEY, token);
    }
}

pub fn clear_token() {
    if let Some(s) = storage() {
        let _ = s.remove_item(TOKEN_KEY);
    }
}

/// ws:// or wss:// address of the server.
pub fn ws_url() -> String {
    if !API_BASE.is_empty() {
        let base = API_BASE.trim_end_matches('/');
        let base = base.replacen("https://", "wss://", 1).replacen("http://", "ws://", 1);
        return format!("{base}/ws");
    }
    let loc = web_sys::window().map(|w| w.location());
    let host = loc.as_ref().and_then(|l| l.host().ok()).unwrap_or_default();
    let secure = loc.and_then(|l| l.protocol().ok()).as_deref() == Some("https:");
    format!("{}://{host}/ws", if secure { "wss" } else { "ws" })
}

// ── HTTP helpers ──

fn authed(req: RequestBuilder, token: &str) -> RequestBuilder {
    req.header("Authorization", &format!("Bearer {token}"))
}

async fn read<T: DeserializeOwned>(resp: Result<Response, gloo_net::Error>) -> ApiResult<T> {
    let resp = resp.map_err(|_| Fail::Network)?;
    if resp.ok() {
        resp.json::<T>().await.map_err(|_| Fail::Network)
    } else {
        match resp.json::<ApiError>().await {
            Ok(e) => Err(Fail::Api(e.code)),
            Err(_) => Err(Fail::Network),
        }
    }
}

async fn send_json<B: Serialize, T: DeserializeOwned>(req: RequestBuilder, body: &B) -> ApiResult<T> {
    let req = req.json(body).map_err(|_| Fail::Network)?;
    read(req.send().await).await
}

// ── Endpoints ──

pub async fn request_code(phone: &str) -> ApiResult<RequestCodeResponse> {
    send_json(Request::post(&url("/api/auth/request-code")), &RequestCode { phone: phone.into() }).await
}

pub async fn verify(phone: &str, code: &str) -> ApiResult<VerifyResponse> {
    send_json(Request::post(&url("/api/auth/verify")), &VerifyCode { phone: phone.into(), code: code.into() })
        .await
}

pub async fn logout(token: &str) {
    let _ = authed(Request::post(&url("/api/auth/logout")), token).send().await;
}

pub async fn me(token: &str) -> ApiResult<User> {
    read(authed(Request::get(&url("/api/me")), token).send().await).await
}

pub async fn set_name(token: &str, name: &str) -> ApiResult<User> {
    send_json(authed(Request::put(&url("/api/me")), token), &UpdateProfile { name: name.into() }).await
}

pub async fn chats(token: &str) -> ApiResult<Vec<ChatSummary>> {
    read(authed(Request::get(&url("/api/chats")), token).send().await).await
}

pub async fn messages(token: &str, chat_id: i64) -> ApiResult<Vec<Message>> {
    read(authed(Request::get(&url(&format!("/api/chats/{chat_id}/messages"))), token).send().await).await
}

pub async fn start_chat(token: &str, phone: &str) -> ApiResult<ChatSummary> {
    send_json(authed(Request::post(&url("/api/chats")), token), &StartChat { phone: phone.into() }).await
}

/// Deletes a chat: only for me, or for both people.
pub async fn delete_chat(token: &str, chat_id: i64, for_everyone: bool) -> ApiResult<()> {
    let path = format!("/api/chats/{chat_id}?for_everyone={for_everyone}");
    let resp = authed(Request::delete(&url(&path)), token).send().await.map_err(|_| Fail::Network)?;
    if resp.ok() {
        return Ok(());
    }
    match resp.json::<ApiError>().await {
        Ok(e) => Err(Fail::Api(e.code)),
        Err(_) => Err(Fail::Network),
    }
}
