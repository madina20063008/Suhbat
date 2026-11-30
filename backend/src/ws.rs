//! Real-time messaging over WebSockets.

use std::time::{Duration, Instant};

use axum::extract::State;
use axum::extract::ws::{Message as WsMessage, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use shared::{ClientMsg, ErrorCode, ServerMsg};

use crate::api::AppState;
use crate::db::UserRow;

/// The client must authenticate within this time after connecting.
const AUTH_TIMEOUT: Duration = Duration::from_secs(10);
/// Flood protection: at most this many messages per window, per connection.
const RATE_LIMIT: u32 = 30;
const RATE_WINDOW: Duration = Duration::from_secs(10);

pub async fn handler(ws: WebSocketUpgrade, State(st): State<AppState>) -> Response {
    ws.max_message_size(64 * 1024).on_upgrade(move |socket| run(socket, st))
}

fn to_ws(msg: &ServerMsg) -> WsMessage {
    WsMessage::Text(serde_json::to_string(msg).unwrap_or_default().into())
}

async fn authenticate(socket: &mut WebSocket, st: &AppState) -> Option<UserRow> {
    let first = tokio::time::timeout(AUTH_TIMEOUT, socket.recv()).await.ok()??.ok()?;
    let WsMessage::Text(text) = first else { return None };
    let Ok(ClientMsg::Auth { token }) = serde_json::from_str(text.as_str()) else { return None };
    st.db.user_by_token(&token).ok().flatten()
}

async fn run(mut socket: WebSocket, st: AppState) {
    let Some(user) = authenticate(&mut socket, &st).await else {
        let _ = socket.send(to_ws(&ServerMsg::Error { code: ErrorCode::Unauthorized })).await;
        return;
    };
    let uid = user.id;
    if socket.send(to_ws(&ServerMsg::Ready { user: st.public_user(&user) })).await.is_err() {
        return;
    }

    let (conn_id, mut events, came_online) = st.hub.connect(uid);
    if came_online {
        broadcast_presence(&st, uid, true);
    }

    let (mut sink, mut stream) = socket.split();

    // Hub events → this browser.
    let mut send_task = tokio::spawn(async move {
        while let Some(msg) = events.recv().await {
            if sink.send(to_ws(&msg)).await.is_err() {
                break;
            }
        }
    });

    // This browser → server.
    let st2 = st.clone();
    let mut recv_task = tokio::spawn(async move {
        let mut window_start = Instant::now();
        let mut count = 0u32;
        while let Some(Ok(frame)) = stream.next().await {
            let text = match frame {
                WsMessage::Text(t) => t,
                WsMessage::Close(_) => break,
                _ => continue,
            };
            if window_start.elapsed() > RATE_WINDOW {
                window_start = Instant::now();
                count = 0;
            }
            count += 1;
            if count > RATE_LIMIT {
                st2.hub.send(uid, &ServerMsg::Error { code: ErrorCode::TooManyRequests });
                continue;
            }
            match serde_json::from_str::<ClientMsg>(text.as_str()) {
                Ok(msg) => handle(&st2, uid, msg),
                Err(_) => st2.hub.send(uid, &ServerMsg::Error { code: ErrorCode::InvalidInput }),
            }
        }
    });

    // When either side ends, stop the other.
    tokio::select! {
        _ = &mut send_task => recv_task.abort(),
        _ = &mut recv_task => send_task.abort(),
    }

    if st.hub.disconnect(uid, conn_id) {
        broadcast_presence(&st, uid, false);
    }
}

fn broadcast_presence(st: &AppState, uid: i64, online: bool) {
    if let Ok(contacts) = st.db.contacts(uid) {
        st.hub.send_all(&contacts, &ServerMsg::Presence { user_id: uid, online });
    }
}

fn handle(st: &AppState, uid: i64, msg: ClientMsg) {
    let result: Result<(), ErrorCode> = (|| {
        match msg {
            ClientMsg::Auth { .. } => Ok(()),
            ClientMsg::Send { chat_id, text } => {
                let text = shared::clean_message(&text).ok_or(ErrorCode::InvalidInput)?;
                let peer = member_peer(st, chat_id, uid)?;
                let message = st.db.add_message(chat_id, uid, &text).map_err(internal)?;
                // Both people get it, including the sender's other tabs.
                st.hub.send_all(&[uid, peer], &ServerMsg::Message { message });
                Ok(())
            }
            ClientMsg::Typing { chat_id } => {
                let peer = member_peer(st, chat_id, uid)?;
                st.hub.send(peer, &ServerMsg::Typing { chat_id, user_id: uid });
                Ok(())
            }
            ClientMsg::Read { chat_id } => {
                let peer = member_peer(st, chat_id, uid)?;
                let up_to = st.db.mark_read(chat_id, uid).map_err(internal)?;
                st.hub.send_all(&[uid, peer], &ServerMsg::Read { chat_id, reader_id: uid, up_to });
                Ok(())
            }
        }
    })();
    if let Err(code) = result {
        st.hub.send(uid, &ServerMsg::Error { code });
    }
}

/// The other person in the chat, or NotFound if `uid` is not a member.
fn member_peer(st: &AppState, chat_id: i64, uid: i64) -> Result<i64, ErrorCode> {
    st.db.chat_peer(chat_id, uid).map_err(internal)?.ok_or(ErrorCode::NotFound)
}

fn internal(e: rusqlite::Error) -> ErrorCode {
    tracing::error!("database error: {e}");
    ErrorCode::Internal
}
