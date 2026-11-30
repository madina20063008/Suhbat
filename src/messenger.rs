//! The main messenger screen: chat list on the left, open chat on the right.
//! On phones only one of the two is shown at a time.

use std::time::Duration;

use leptos::ev::SubmitEvent;
use leptos::prelude::*;

use crate::chat::{self, Chat, Message, Status};
use crate::i18n::{tr, Lang};
use crate::{phone, LangSwitcher};

/// Shared messenger state, provided to all child components.
#[derive(Clone, Copy)]
struct Store {
    chats: RwSignal<Vec<Chat>>,
    selected: RwSignal<Option<u32>>,
    /// The chat whose partner is currently "typing…".
    typing: RwSignal<Option<u32>>,
}

/// Current local time as "HH:MM".
fn now() -> String {
    let d = js_sys::Date::new_0();
    format!("{:02}:{:02}", d.get_hours(), d.get_minutes())
}

#[component]
pub fn Messenger(phone: String, #[prop(into)] on_logout: Callback<()>) -> impl IntoView {
    let store = Store {
        chats: RwSignal::new(chat::demo_chats()),
        selected: RwSignal::new(None),
        typing: RwSignal::new(None),
    };
    provide_context(store);
    let me = phone::format_international(&phone);

    view! {
        <div class=move || {
            if store.selected.get().is_some() { "messenger has-chat" } else { "messenger" }
        }>
            <Sidebar me=me on_logout=on_logout />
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
fn Avatar(name: String, id: u32, #[prop(default = false)] online: bool) -> impl IntoView {
    view! {
        <span
            class="avatar"
            style=format!("background: hsl({} 55% 42%)", chat::hue(id))
            aria-hidden="true"
        >
            {chat::initials(&name)}
            {online.then(|| view! { <span class="dot"></span> })}
        </span>
    }
}

#[component]
fn Sidebar(me: String, on_logout: Callback<()>) -> impl IntoView {
    let store = expect_context::<Store>();
    let lang = expect_context::<RwSignal<Lang>>();
    let t = move || tr(lang.get());
    let search = RwSignal::new(String::new());

    let rows = move || {
        let t = t();
        let query = search.get();
        let selected = store.selected.get();
        let typing = store.typing.get();
        store.chats.with(|chats| {
            let found = chat::filter(chats, &query);
            if found.is_empty() {
                return view! { <li class="empty muted">{t.no_results}</li> }.into_any();
            }
            found
                .into_iter()
                .map(|c| {
                    let id = c.id;
                    let active = selected == Some(id);
                    let is_typing = typing == Some(id);
                    let last = c.messages.last();
                    let preview = match last {
                        _ if is_typing => t.typing.to_string(),
                        Some(m) if m.from_me => format!("{}: {}", t.you, m.text),
                        Some(m) => m.text.clone(),
                        None => String::new(),
                    };
                    let time = last.map(|m| m.time.clone()).unwrap_or_default();
                    let unread = c.unread;
                    view! {
                        <li>
                            <button
                                class=if active { "chat-row active" } else { "chat-row" }
                                aria-current=if active { "true" } else { "false" }
                                on:click=move |_| {
                                    store.selected.set(Some(id));
                                    store.chats.update(|cs| chat::open(cs, id));
                                }
                            >
                                <Avatar name=c.name.clone() id=id online=c.online />
                                <span class="row-main">
                                    <span class="row-top">
                                        <span class="name">{c.name.clone()}</span>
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
                        <span>"Suhbat"</span>
                        <small>{me}</small>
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
            <div class="search">
                <input
                    type="search"
                    placeholder=move || t().search
                    aria-label=move || t().search
                    prop:value=move || search.get()
                    on:input=move |ev| search.set(event_target_value(&ev))
                />
            </div>
            <ul class="chat-list">{rows}</ul>
        </aside>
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

/// After I send a message: it gets read, the partner "types", then replies.
fn simulate_reply(store: Store, id: u32) {
    set_timeout(
        move || {
            store.chats.try_update(|cs| chat::mark_read(cs, id));
            store.typing.try_set(Some(id));
            set_timeout(
                move || {
                    let open = store.selected.try_get_untracked().flatten() == Some(id);
                    store.chats.try_update(|cs| {
                        let count = cs.iter().find(|c| c.id == id).map_or(0, |c| c.messages.len());
                        chat::receive(cs, id, chat::reply_for(count).to_string(), now(), open);
                    });
                    if store.typing.try_get_untracked().flatten() == Some(id) {
                        store.typing.try_set(None);
                    }
                },
                Duration::from_millis(1800),
            );
        },
        Duration::from_millis(700),
    );
}

#[component]
fn ChatView(id: u32) -> impl IntoView {
    let store = expect_context::<Store>();
    let lang = expect_context::<RwSignal<Lang>>();
    let t = move || tr(lang.get());

    let (name, online) = store
        .chats
        .with_untracked(|cs| cs.iter().find(|c| c.id == id).map(|c| (c.name.clone(), c.online)))
        .unwrap_or_default();
    let messages = move || {
        store
            .chats
            .with(|cs| cs.iter().find(|c| c.id == id).map(|c| c.messages.clone()))
            .unwrap_or_default()
    };
    let is_typing = move || store.typing.get() == Some(id);

    let draft = RwSignal::new(String::new());
    let list_ref = NodeRef::<leptos::html::Div>::new();
    let input_ref = NodeRef::<leptos::html::Input>::new();

    // Focus the message box when the chat opens.
    Effect::new(move |_| {
        if let Some(el) = input_ref.get() {
            let _ = el.focus();
        }
    });

    // Keep the newest message in view.
    Effect::new(move |_| {
        let _ = store.chats.with(|cs| cs.iter().find(|c| c.id == id).map(|c| c.messages.len()));
        let _ = is_typing();
        request_animation_frame(move || {
            if let Some(el) = list_ref.get_untracked() {
                el.set_scroll_top(el.scroll_height());
            }
        });
    });

    let send = move |ev: SubmitEvent| {
        ev.prevent_default();
        let text = draft.get_untracked().trim().to_string();
        if text.is_empty() {
            return;
        }
        draft.set(String::new());
        store.chats.update(|cs| chat::send(cs, id, text, now()));
        simulate_reply(store, id);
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
                <Avatar name=name.clone() id=id online=online />
                <div class="chat-title">
                    <div class="name">{name.clone()}</div>
                    <div class=move || if is_typing() { "status typing" } else { "status" }>
                        {move || {
                            if is_typing() {
                                t().typing
                            } else if online {
                                t().online
                            } else {
                                t().last_seen
                            }
                        }}
                    </div>
                </div>
            </header>

            <div class="messages" node_ref=list_ref role="log" aria-live="polite">
                <For
                    each=messages
                    key=|m: &Message| (m.id, m.status)
                    children=move |m: Message| {
                        let mine = m.from_me;
                        let read = m.status == Status::Read;
                        view! {
                            <div class=if mine { "msg mine" } else { "msg" }>
                                <p class="text">{m.text}</p>
                                <span class="meta">
                                    {m.time}
                                    {mine
                                        .then(|| {
                                            view! {
                                                <span
                                                    class=if read { "ticks read" } else { "ticks" }
                                                    aria-label=move || if read { t().read } else { t().sent }
                                                >
                                                    {if read { "✓✓" } else { "✓" }}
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
                    on:input=move |ev| draft.set(event_target_value(&ev))
                />
                <button
                    type="submit"
                    class="send"
                    aria-label=move || t().send
                    title=move || t().send
                    disabled=move || draft.get().trim().is_empty()
                >
                    "➤"
                </button>
            </form>
        </div>
    }
}
