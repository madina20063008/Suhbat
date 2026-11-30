//! Types shared by the frontend and the backend.
//!
//! Because both sides compile against the same definitions, the JSON they
//! exchange can never drift apart: a renamed field is a compile error, not
//! a bug found in production.

pub mod phone;

use serde::{Deserialize, Serialize};

pub const MAX_MESSAGE_CHARS: usize = 4000;
pub const MAX_NAME_CHARS: usize = 64;
/// Seconds before a new SMS code may be requested for the same number.
pub const RESEND_SECONDS: u32 = 60;

// ───────────── Data ─────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct User {
    pub id: i64,
    /// 9 local digits, e.g. "901234567".
    pub phone: String,
    pub name: String,
    pub online: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub id: i64,
    pub chat_id: i64,
    pub sender_id: i64,
    pub text: String,
    /// Unix time in milliseconds.
    pub sent_at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChatSummary {
    pub id: i64,
    pub peer: User,
    pub last_message: Option<Message>,
    /// Messages from the peer I have not read yet.
    pub unread: u32,
    /// Highest message id the peer has read (for ✓✓ ticks).
    pub peer_last_read: i64,
}

// ───────────── HTTP API ─────────────

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RequestCode {
    pub phone: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RequestCodeResponse {
    pub resend_after: u32,
    /// Only set when the server runs in demo mode (no real SMS gateway).
    pub demo_code: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VerifyCode {
    pub phone: String,
    pub code: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VerifyResponse {
    pub token: String,
    pub user: User,
    /// True for new users, who still have to choose a display name.
    pub needs_name: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpdateProfile {
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StartChat {
    pub phone: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidPhone,
    InvalidInput,
    TooManyRequests,
    WrongCode,
    CodeExpired,
    TooManyAttempts,
    Unauthorized,
    NotFound,
    OwnNumber,
    Internal,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ApiError {
    pub code: ErrorCode,
}

// ───────────── WebSocket protocol ─────────────

/// Browser → server.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    /// Must be the first message. The token is sent inside the socket rather
    /// than in the URL, so it never shows up in proxy or server access logs.
    Auth { token: String },
    Send { chat_id: i64, text: String },
    Typing { chat_id: i64 },
    Read { chat_id: i64 },
}

/// Server → browser.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMsg {
    Ready { user: User },
    Message { message: Message },
    Typing { chat_id: i64, user_id: i64 },
    Read { chat_id: i64, reader_id: i64, up_to: i64 },
    Presence { user_id: i64, online: bool },
    /// The chat was deleted (for everyone, or by me in another tab).
    ChatDeleted { chat_id: i64 },
    Error { code: ErrorCode },
}

// ───────────── Validation (used on both sides) ─────────────

/// Trimmed message text, or None if empty or too long.
pub fn clean_message(text: &str) -> Option<String> {
    let t = text.trim();
    (!t.is_empty() && t.chars().count() <= MAX_MESSAGE_CHARS).then(|| t.to_string())
}

/// Trimmed display name with inner whitespace collapsed, or None if invalid.
pub fn clean_name(name: &str) -> Option<String> {
    let n = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let ok = !n.is_empty()
        && n.chars().count() <= MAX_NAME_CHARS
        && !n.chars().any(char::is_control);
    ok.then_some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_trimmed_and_limited() {
        assert_eq!(clean_message("  salom  ").as_deref(), Some("salom"));
        assert_eq!(clean_message("   "), None);
        assert!(clean_message(&"a".repeat(MAX_MESSAGE_CHARS)).is_some());
        assert!(clean_message(&"a".repeat(MAX_MESSAGE_CHARS + 1)).is_none());
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name("  Aziz   Karimov ").as_deref(), Some("Aziz Karimov"));
        assert_eq!(clean_name(""), None);
        assert_eq!(clean_name("a\u{0007}b"), None);
        assert!(clean_name(&"x".repeat(MAX_NAME_CHARS + 1)).is_none());
    }

    #[test]
    fn protocol_json_shape_is_stable() {
        let json = serde_json::to_string(&ClientMsg::Send { chat_id: 7, text: "hi".into() }).unwrap();
        assert_eq!(json, r#"{"type":"send","chat_id":7,"text":"hi"}"#);
        let back: ServerMsg =
            serde_json::from_str(r#"{"type":"presence","user_id":3,"online":true}"#).unwrap();
        assert_eq!(back, ServerMsg::Presence { user_id: 3, online: true });
        let err = serde_json::to_string(&ApiError { code: ErrorCode::WrongCode }).unwrap();
        assert_eq!(err, r#"{"code":"wrong_code"}"#);
    }
}
