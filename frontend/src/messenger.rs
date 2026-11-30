//! The messenger: chat list on the left, open chat on the right
//! (one at a time on phones), kept live over a WebSocket.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures::channel::mpsc::{UnboundedSender, unbounded};
use futures::{SinkExt, StreamExt, future};
use gloo_net::websocket::Message as WsMessage;
use gloo_net::websocket::futures::WebSocket;
use gloo_timers::future::TimeoutFuture;
use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{ClientMsg, Message, ServerMsg, phone};

use crate::chat::{self, Chat};
use crate::i18n::{Lang, tr};
use crate::login::error_text;
use crate::{LangSwitcher, Session, api};

/// How long "typing…" stays visible after the last typing event.
const TYPING_SHOWN_MS: f64 = 3500.0;
/// Send at most one typing event per this interval.
const TYPING_SEND_EVERY_MS: f64 = 2500.0;

/// Shared messenger state, provided to all child components.
#[derive(Clone, Copy)]
struct Store {
    me: i64,
    token: StoredValue<String>,
    chats: RwSignal<Vec<Chat>>,
    /// False until the chat list arrives the first time.
    list_loaded: RwSignal<bool>,
    selected: RwSignal<Option<i64>>,
    /// chat id → time (ms) until which the peer is shown as typing.
    typing: RwSignal<HashMap<i64, f64>>,
    connected: RwSignal<bool>,
    /// Queue of messages for the open WebSocket, if any.
    outbox: StoredValue<Option<UnboundedSender<ClientMsg>>>,
    logout: Callback<()>,
}

impl Store {
    /// Sends a message over the WebSocket; false if not connected.
    fn send(&self, msg: ClientMsg) -> bool {
        self.outbox
            .try_with_value(|o| o.as_ref().is_some_and(|tx| tx.unbounded_send(msg).is_ok()))
            .unwrap_or(false)
    }

    fn reload_chats(self) {
        spawn_local(async move {
            let Some(token) = self.token.try_get_value() else { return };
            match api::chats(&token).await {
                Ok(list) => {
                    self.chats.try_set(list.into_iter().map(Chat::from).collect());
                    self.list_loaded.try_set(true);
                }
                Err(api::Fail::Api(shared::ErrorCode::Unauthorized)) => self.logout.run(()),
                Err(_) => {}
            }
        });
    }

    fn load_history(self, id: i64) {
        spawn_local(async move {
            let Some(token) = self.token.try_get_value() else { return };
            if let Ok(messages) = api::messages(&token, id).await {
                self.chats.try_update(|cs| chat::set_history(cs, id, messages));
            }
        });
    }

    /// Drops a deleted chat from the list and closes it if it was open.
    fn remove_chat(self, id: i64) {
        self.chats.try_update(|cs| chat::remove_chat(cs, id));
        if self.selected.try_get_untracked().flatten() == Some(id) {
            self.selected.try_set(None);
        }
        self.typing.try_update(|t| {
            t.remove(&id);
        });
    }

    fn select(self, id: i64) {
        self.selected.set(Some(id));
        self.chats.update(|cs| chat::open(cs, id));
        self.send(ClientMsg::Read { chat_id: id });
    }

    fn handle(self, event: ServerMsg) {
        match event {
            ServerMsg::Ready { .. } => {
                self.connected.set(true);
                // Catch up on anything missed while disconnected.
                self.reload_chats();
            }
            ServerMsg::Message { message } => {
                let chat_id = message.chat_id;
                let mine = message.sender_id == self.me;
                let open = self.selected.get_untracked() == Some(chat_id);
                let known = self
                    .chats
                    .try_update(|cs| chat::add_message(cs, message, self.me, open))
                    .unwrap_or(true);
                if !known {
                    self.reload_chats();
                }
                if !mine {
                    self.typing.update(|t| {
                        t.remove(&chat_id);
                    });
                    if open {
                        self.send(ClientMsg::Read { chat_id });
                    }
                }
            }
            ServerMsg::Typing { chat_id, user_id } if user_id != self.me => {
                self.typing.update(|t| {
                    t.insert(chat_id, js_sys::Date::now() + TYPING_SHOWN_MS);
                });
            }
            ServerMsg::Typing { .. } => {}
            ServerMsg::Read { chat_id, reader_id, up_to } => {
                self.chats.update(|cs| chat::apply_read(cs, chat_id, reader_id, up_to, self.me));
            }
            ServerMsg::Presence { user_id, online } => {
                self.chats.update(|cs| chat::set_presence(cs, user_id, online));
            }
            ServerMsg::ChatDeleted { chat_id } => self.remove_chat(chat_id),
            ServerMsg::Error { code: shared::ErrorCode::Unauthorized } => self.logout.run(()),
            ServerMsg::Error { code } => {
                leptos::logging::warn!("server error: {code:?}");
            }
        }
    }
}

/// Keeps a WebSocket open while `alive`, reconnecting with growing pauses.
fn run_connection(store: Store, alive: Arc<AtomicBool>) {
    spawn_local(async move {
        let mut pause_ms = 1000;
        while alive.load(Ordering::Relaxed) {
            if let Ok(ws) = WebSocket::open(&api::ws_url()) {
                let (mut sink, mut stream) = ws.split();
                let token = store.token.try_get_value().unwrap_or_default();
                let auth = serde_json::to_string(&ClientMsg::Auth { token }).unwrap_or_default();
                if sink.send(WsMessage::Text(auth)).await.is_ok() {
                    let (tx, mut rx) = unbounded::<ClientMsg>();
                    let outgoing = async move {
                        while let Some(msg) = rx.next().await {
                            let text = serde_json::to_string(&msg).unwrap_or_default();
                            if sink.send(WsMessage::Text(text)).await.is_err() {
                                break;
                            }
                        }
                    };
                    let incoming = async {
                        while let Some(Ok(WsMessage::Text(text))) = stream.next().await {
                            let Ok(event) = serde_json::from_str::<ServerMsg>(&text) else { continue };
                            if matches!(event, ServerMsg::Ready { .. }) {
                                store.outbox.try_set_value(Some(tx.clone()));
                                pause_ms = 1000;
                            }
                            store.handle(event);
                        }
                    };
                    let stop = {
                        let alive = alive.clone();
                        async move {
                            while alive.load(Ordering::Relaxed) {
                                TimeoutFuture::new(300).await;
                            }
                        }
                    };
                    // Run until the socket closes or the user logs out.
                    future::select(future::select(Box::pin(outgoing), Box::pin(incoming)), Box::pin(stop))
                        .await;
                }
            }
            store.outbox.try_set_value(None);
            store.connected.try_set(false);
            if !alive.load(Ordering::Relaxed) {
                break;
            }
            TimeoutFuture::new(pause_ms).await;
            pause_ms = (pause_ms * 2).min(15_000);
        }
    });
}

/// "14:05" for today, "28.11" for older days.
fn short_time(ms: i64) -> String {
    let d = js_sys::Date::new(&(ms as f64).into());
    let today = js_sys::Date::new_0();
    if d.to_date_string() == today.to_date_string() {
        format!("{:02}:{:02}", d.get_hours(), d.get_minutes())
    } else {
        format!("{:02}.{:02}", d.get_date(), d.get_month() + 1)
    }
}

fn clock(ms: i64) -> String {
    let d = js_sys::Date::new(&(ms as f64).into());
    format!("{:02}:{:02}", d.get_hours(), d.get_minutes())
}

#[component]
pub fn Messenger(session: Session, on_logout: Callback<()>) -> impl IntoView {
    let store = Store {
        me: session.user.id,
        token: StoredValue::new(session.token.clone()),
        chats: RwSignal::new(Vec::new()),
        list_loaded: RwSignal::new(false),
        selected: RwSignal::new(None),
        typing: RwSignal::new(HashMap::new()),
        connected: RwSignal::new(false),
        outbox: StoredValue::new(None),
        logout: on_logout,
    };
    provide_context(store);

    store.reload_chats();
    let alive = Arc::new(AtomicBool::new(true));
    run_connection(store, alive.clone());
    on_cleanup(move || alive.store(false, Ordering::Relaxed));

    // Hide "typing…" once it is out of date.
    if let Ok(handle) = set_interval_with_handle(
        move || {
            let now = js_sys::Date::now();
            if store.typing.with_untracked(|t| t.values().any(|&until| until <= now)) {
                store.typing.update(|t| t.retain(|_, until| *until > now));
            }
        },
        Duration::from_millis(500),
    ) {
        on_cleanup(move || handle.clear());
    }

    view! {
        <div class=move || {
            if store.selected.get().is_some() { "messenger has-chat" } else { "messenger" }
        }>
            <Sidebar user=session.user on_logout=on_logout />
            <section class="pane">
                {move || match store.selected.get() {
                    None => view! { <EmptyPane /> }.into_any(),
                    Some(id) => view! { <ChatView id=id /> }.into_any(),
                }}
            </section>
        </div>
    }
}

#[component]
fn Avatar(name: String, id: i64, #[prop(into)] online: Signal<bool>) -> impl IntoView {
    view! {
        <span
            class="avatar"
            style=format!("background: hsl({} 55% 42%)", chat::hue(id))
            aria-hidden="true"
        >
            {chat::initials(&name)}
            {move || online.get().then(|| view! { <span class="dot"></span> })}
        </span>
    }
}

#[component]
fn Sidebar(user: shared::User, on_logout: Callback<()>) -> impl IntoView {
    let store = expect_context::<Store>();
    let lang = expect_context::<RwSignal<Lang>>();
    let t = move || tr(lang.get());
    let search = RwSignal::new(String::new());
    let show_new = RwSignal::new(false);

    let rows = move || {
        let t = t();
        if !store.list_loaded.get() {
            return view! { <li class="empty muted">{t.loading}</li> }.into_any();
        }
        let query = search.get();
        let selected = store.selected.get();
        let typing = store.typing.get();
        store.chats.with(|chats| {
            if chats.is_empty() {
                return view! { <li class="empty muted">{t.no_chats}</li> }.into_any();
            }
            let found = chat::filter(chats, &query);
            if found.is_empty() {
                return view! { <li class="empty muted">{t.no_results}</li> }.into_any();
            }
            found
                .into_iter()
                .map(|c| {
                    let id = c.id;
                    let active = selected == Some(id);
                    let is_typing = typing.contains_key(&id);
                    let last = c.messages.last();
                    let preview = match last {
                        _ if is_typing => t.typing.to_string(),
                        Some(m) if m.sender_id == store.me => format!("{}: {}", t.you, m.text),
                        Some(m) => m.text.clone(),
                        None => String::new(),
                    };
                    let time = last.map(|m| short_time(m.sent_at)).unwrap_or_default();
                    let unread = c.unread;
                    view! {
                        <li>
                            <button
                                class=if active { "chat-row active" } else { "chat-row" }
                                aria-current=if active { "true" } else { "false" }
                                on:click=move |_| store.select(id)
                            >
                                <Avatar name=c.peer.name.clone() id=c.peer.id online=c.peer.online />
                                <span class="row-main">
                                    <span class="row-top">
                                        <span class="name">{c.peer.name.clone()}</span>
                                        <span class="time">{time}</span>
                                    </span>
                                    <span class="row-bottom">
                                        <span class=if is_typing { "preview typing" } else { "preview" }>
                                            {preview}
                                        </span>
                                        {(unread > 0).then(|| view! { <span class="badge">{unread}</span> })}
                                    </span>
                                </span>
                            </button>
                        </li>
                    }
                })
                .collect_view()
                .into_any()
        })
    };

    view! {
        <aside class="sidebar">
            <header class="side-head">
                <div class="brand">
                    <span class="logo" aria-hidden="true">"S"</span>
                    <span class="me">
                        <span>{user.name.clone()}</span>
                        <small>{phone::format_international(&user.phone)}</small>
                    </span>
                </div>
                <div class="side-actions">
                    <LangSwitcher />
                    <button
                        class="icon-btn"
                        title=move || t().logout
                        aria-label=move || t().logout
                        on:click=move |_| on_logout.run(())
                    >
                        <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor"
                            stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                            <path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4" />
                            <path d="M16 17l5-5-5-5" />
                            <path d="M21 12H9" />
                        </svg>
                    </button>
                </div>
            </header>
            {move || {
                (!store.connected.get())
                    .then(|| view! { <div class="banner" role="status">{move || t().connecting}</div> })
            }}
            <div class="search">
                <input
                    type="search"
                    placeholder=move || t().search
                    aria-label=move || t().search
                    prop:value=move || search.get()
                    on:input=move |ev| search.set(event_target_value(&ev))
                />
                <button
                    class="add-btn"
                    title=move || t().new_chat
                    aria-label=move || t().new_chat
                    aria-expanded=move || show_new.get().to_string()
                    on:click=move |_| show_new.update(|s| *s = !*s)
                >
                    "+"
                </button>
            </div>
            {move || show_new.get().then(|| view! { <NewChat on_close=move |_| show_new.set(false) /> })}
            <ul class="chat-list">{rows}</ul>
        </aside>
    }
}

/// Start a chat with another registered user by phone number.
#[component]
fn NewChat(#[prop(into)] on_close: Callback<()>) -> impl IntoView {
    let store = expect_context::<Store>();
    let lang = expect_context::<RwSignal<Lang>>();
    let t = move || tr(lang.get());
    let digits = RwSignal::new(String::new());
    let error = RwSignal::new(None::<api::Fail>);
    let busy = RwSignal::new(false);
    let input = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        if let Some(el) = input.get() {
            let _ = el.focus();
        }
    });

    let submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        let number = digits.get_untracked();
        if busy.get_untracked() {
            return;
        }
        if !phone::is_valid(&number) {
            error.set(Some(api::Fail::Api(shared::ErrorCode::InvalidPhone)));
            return;
        }
        busy.set(true);
        spawn_local(async move {
            let result = api::start_chat(&store.token.get_value(), &number).await;
            busy.set(false);
            match result {
                Ok(summary) => {
                    let id = summary.id;
                    store.chats.update(|cs| chat::add_chat(cs, summary));
                    store.select(id);
                    on_close.run(());
                }
                Err(fail) => error.set(Some(fail)),
            }
        });
    };

    view! {
        <form class="new-chat" on:submit=submit novalidate=true>
            <label for="new-phone" class="small muted">{move || t().new_chat_hint}</label>
            <div class="phone-field" class:invalid=move || error.get().is_some()>
                <span class="prefix" aria-hidden="true">"+998"</span>
                <input
                    id="new-phone"
                    node_ref=input
                    type="tel"
                    inputmode="numeric"
                    placeholder="90 123 45 67"
                    prop:value=move || phone::format_local(&digits.get())
                    on:input=move |ev| {
                        digits.set(phone::normalize(&event_target_value(&ev)));
                        error.set(None);
                    }
                />
            </div>
            {move || error.get().map(|f| view! { <p class="error" role="alert">{move || error_text(t(), f)}</p> })}
            <div class="row">
                <button type="button" class="link" on:click=move |_| on_close.run(())>
                    {move || t().cancel}
                </button>
                <button class="btn small-btn" type="submit" disabled=move || busy.get() || digits.get().len() < 9>
                    {move || t().start}
                </button>
            </div>
        </form>
    }
}

#[component]
fn EmptyPane() -> impl IntoView {
    let lang = expect_context::<RwSignal<Lang>>();
    let t = move || tr(lang.get());
    view! {
        <div class="empty-pane">
            <div class="empty-icon" aria-hidden="true">"💬"</div>
            <h2>{move || t().select_chat}</h2>
            <p class="muted">{move || t().select_chat_hint}</p>
        </div>
    }
}

#[component]
fn ChatView(id: i64) -> impl IntoView {
    let store = expect_context::<Store>();
    let lang = expect_context::<RwSignal<Lang>>();
    let t = move || tr(lang.get());

    let chat = Memo::new(move |_| store.chats.with(|cs| cs.iter().find(|c| c.id == id).cloned()));
    let (name, peer_id) = chat
        .get_untracked()
        .map(|c| (c.peer.name, c.peer.id))
        .unwrap_or_default();
    let online = Signal::derive(move || chat.with(|c| c.as_ref().is_some_and(|c| c.peer.online)));
    let is_typing = move || store.typing.with(|t| t.contains_key(&id));
    let messages = move || chat.with(|c| c.as_ref().map(|c| c.messages.clone()).unwrap_or_default());
    let loaded = move || chat.with(|c| c.as_ref().is_some_and(|c| c.loaded));

    // Fetch the full history whenever it isn't loaded (first open, or after a reconnect).
    let needs_history = Memo::new(move |_| chat.with(|c| c.as_ref().is_some_and(|c| !c.loaded)));
    Effect::new(move |_| {
        if needs_history.get() {
            store.load_history(id);
        }
    });

    let confirm_delete = RwSignal::new(false);
    let dialog_name = name.clone();

    let draft = RwSignal::new(String::new());
    let last_typing_sent = StoredValue::new(0.0f64);
    let list_ref = NodeRef::<leptos::html::Div>::new();
    let input_ref = NodeRef::<leptos::html::Input>::new();

    Effect::new(move |_| {
        if let Some(el) = input_ref.get() {
            let _ = el.focus();
        }
    });

    // Keep the newest message in view.
    Effect::new(move |_| {
        let _ = chat.with(|c| c.as_ref().map(|c| c.messages.len()));
        let _ = is_typing();
        request_animation_frame(move || {
            if let Some(el) = list_ref.get_untracked() {
                el.set_scroll_top(el.scroll_height());
            }
        });
    });

    let send = move |ev: SubmitEvent| {
        ev.prevent_default();
        let Some(text) = shared::clean_message(&draft.get_untracked()) else { return };
        if store.send(ClientMsg::Send { chat_id: id, text }) {
            draft.set(String::new());
            last_typing_sent.set_value(0.0);
        }
    };

    let on_input = move |ev| {
        draft.set(event_target_value(&ev));
        let now = js_sys::Date::now();
        if now - last_typing_sent.get_value() > TYPING_SEND_EVERY_MS
            && store.send(ClientMsg::Typing { chat_id: id })
        {
            last_typing_sent.set_value(now);
        }
    };

    view! {
        <div class="chat">
            <header class="chat-head">
                <button
                    class="icon-btn back"
                    aria-label=move || t().back
                    on:click=move |_| store.selected.set(None)
                >
                    "←"
                </button>
                <Avatar name=name.clone() id=peer_id online=online />
                <div class="chat-title">
                    <div class="name">{name.clone()}</div>
                    <div class=move || if is_typing() { "status typing" } else { "status" }>
                        {move || {
                            if is_typing() {
                                t().typing
                            } else if online.get() {
                                t().online
                            } else {
                                t().last_seen
                            }
                        }}
                    </div>
                </div>
                <button
                    class="icon-btn del-btn"
                    title=move || t().delete_chat
                    aria-label=move || t().delete_chat
                    on:click=move |_| confirm_delete.set(true)
                >
                    <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor"
                        stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                        <path d="M3 6h18" />
                        <path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />
                        <path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6" />
                        <path d="M10 11v6M14 11v6" />
                    </svg>
                </button>
            </header>
            {move || {
                confirm_delete
                    .get()
                    .then(|| {
                        view! {
                            <DeleteDialog
                                id=id
                                name=dialog_name.clone()
                                on_close=move |_| confirm_delete.set(false)
                            />
                        }
                    })
            }}

            <div class="messages" node_ref=list_ref role="log" aria-live="polite">
                {move || {
                    let empty = chat.with(|c| c.as_ref().is_none_or(|c| c.messages.is_empty()));
                    empty.then(|| {
                        let text = if loaded() { t().no_messages } else { t().loading };
                        view! { <p class="center-note muted">{text}</p> }
                    })
                }}
                <For
                    each=messages
                    key=|m: &Message| m.id
                    children=move |m: Message| {
                        let mine = m.sender_id == store.me;
                        let mid = m.id;
                        let read = move || chat.with(|c| c.as_ref().is_some_and(|c| c.is_read(mid)));
                        view! {
                            <div class=if mine { "msg mine" } else { "msg" }>
                                <p class="text">{m.text}</p>
                                <span class="meta">
                                    {clock(m.sent_at)}
                                    {mine
                                        .then(|| {
                                            view! {
                                                <span
                                                    class=move || if read() { "ticks read" } else { "ticks" }
                                                    aria-label=move || if read() { t().read } else { t().sent }
                                                >
                                                    {move || if read() { "✓✓" } else { "✓" }}
                                                </span>
                                            }
                                        })}
                                </span>
                            </div>
                        }
                    }
                />
                {move || {
                    is_typing()
                        .then(|| {
                            view! {
                                <div class="msg typing-bubble" aria-label=move || t().typing>
                                    <span></span>
                                    <span></span>
                                    <span></span>
                                </div>
                            }
                        })
                }}
            </div>

            <form class="composer" on:submit=send>
                <input
                    node_ref=input_ref
                    type="text"
                    autocomplete="off"
                    maxlength="4000"
                    placeholder=move || t().message_placeholder
                    aria-label=move || t().message_placeholder
                    prop:value=move || draft.get()
                    on:input=on_input
                />
                <button
                    type="submit"
                    class="send"
                    aria-label=move || t().send
                    title=move || t().send
                    disabled=move || !store.connected.get() || draft.get().trim().is_empty()
                >
                    "➤"
                </button>
            </form>
        </div>
    }
}

/// Asks before deleting a chat, with the option to delete it for the other person too.
#[component]
fn DeleteDialog(id: i64, name: String, #[prop(into)] on_close: Callback<()>) -> impl IntoView {
    let store = expect_context::<Store>();
    let lang = expect_context::<RwSignal<Lang>>();
    let t = move || tr(lang.get());
    let for_both = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let failed = RwSignal::new(false);
    let cancel_ref = NodeRef::<leptos::html::Button>::new();
    Effect::new(move |_| {
        if let Some(el) = cancel_ref.get() {
            let _ = el.focus();
        }
    });

    let delete = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        failed.set(false);
        let everyone = for_both.get_untracked();
        spawn_local(async move {
            let Some(token) = store.token.try_get_value() else { return };
            let result = api::delete_chat(&token, id, everyone).await;
            busy.try_set(false);
            match result {
                Ok(()) => store.remove_chat(id),
                Err(api::Fail::Api(shared::ErrorCode::Unauthorized)) => store.logout.run(()),
                Err(_) => {
                    failed.try_set(true);
                }
            }
        });
    };

    let name_for_option = name.clone();
    view! {
        <div class="overlay" on:click=move |_| on_close.run(())>
            <div
                class="dialog"
                role="dialog"
                aria-modal="true"
                aria-labelledby="delete-title"
                on:click=|ev| ev.stop_propagation()
                on:keydown=move |ev| {
                    if ev.key() == "Escape" {
                        on_close.run(());
                    }
                }
            >
                <h2 id="delete-title">{move || t().delete_chat}</h2>
                <p class="muted">{move || (t().delete_confirm)(&name)}</p>
                <label class="check" for="delete-both">
                    <input
                        id="delete-both"
                        type="checkbox"
                        aria-labelledby="delete-both-label"
                        prop:checked=move || for_both.get()
                        on:change=move |ev| for_both.set(event_target_checked(&ev))
                    />
                    <span id="delete-both-label">{move || (t().delete_for_both)(&name_for_option)}</span>
                </label>
                {move || failed.get().then(|| view! { <p class="error" role="alert">{move || t().network_error}</p> })}
                <div class="dialog-actions">
                    <button
                        type="button"
                        class="btn secondary small-btn"
                        node_ref=cancel_ref
                        on:click=move |_| on_close.run(())
                    >
                        {move || t().cancel}
                    </button>
                    <button type="button" class="btn danger small-btn" disabled=move || busy.get() on:click=delete>
                        {move || if busy.get() { t().loading } else { t().delete }}
                    </button>
                </div>
            </div>
        </div>
    }
}
