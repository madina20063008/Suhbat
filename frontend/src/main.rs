mod api;
mod chat;
mod i18n;
mod login;
mod messenger;

use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{ErrorCode, User};

use api::Fail;
use i18n::{Lang, tr};
use login::{Login, NameStep};
use messenger::Messenger;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(App);
}

/// A logged-in user and their session token.
#[derive(Clone, PartialEq)]
pub struct Session {
    pub token: String,
    pub user: User,
}

#[derive(Clone, PartialEq)]
enum Screen {
    /// Checking a saved token with the server.
    Loading,
    Login,
    /// New user picking a display name.
    Name(Session),
    Messenger(Session),
}

/// Users who never chose a name are shown by phone number ("+998 …").
fn needs_name(user: &User) -> bool {
    user.name.starts_with('+')
}

#[component]
fn App() -> impl IntoView {
    let lang = RwSignal::new(Lang::load());
    Effect::new(move |_| lang.get().apply());
    provide_context(lang);

    let screen = RwSignal::new(Screen::Login);

    // Stay logged in after a page refresh.
    if let Some(token) = api::load_token() {
        screen.set(Screen::Loading);
        spawn_local(async move {
            match api::me(&token).await {
                Ok(user) => {
                    let s = Session { token, user };
                    screen.set(if needs_name(&s.user) { Screen::Name(s) } else { Screen::Messenger(s) });
                }
                Err(fail) => {
                    if fail == Fail::Api(ErrorCode::Unauthorized) {
                        api::clear_token();
                    }
                    screen.set(Screen::Login);
                }
            }
        });
    }

    let logout = Callback::new(move |_: ()| {
        if let Some(token) = api::load_token() {
            spawn_local(async move { api::logout(&token).await });
        }
        api::clear_token();
        screen.set(Screen::Login);
    });

    move || match screen.get() {
        Screen::Messenger(session) => {
            view! { <Messenger session=session on_logout=logout /> }.into_any()
        }
        other => view! {
            <div class="page">
                <header class="topbar">
                    <div class="brand">
                        <span class="logo" aria-hidden="true">"S"</span>
                        <span>"Suhbat"</span>
                    </div>
                    <LangSwitcher />
                </header>
                <main class="center">
                    <p class="tagline">{move || tr(lang.get()).tagline}</p>
                    {match other {
                        Screen::Loading => {
                            view! { <p class="muted">{move || tr(lang.get()).loading}</p> }.into_any()
                        }
                        Screen::Name(session) => {
                            let token = session.token.clone();
                            view! {
                                <NameStep
                                    token=session.token
                                    on_done=move |user: User| {
                                        screen.set(Screen::Messenger(Session { token: token.clone(), user }))
                                    }
                                />
                            }
                            .into_any()
                        }
                        _ => view! {
                            <Login on_success=move |resp: shared::VerifyResponse| {
                                api::save_token(&resp.token);
                                let s = Session { token: resp.token, user: resp.user };
                                screen.set(if resp.needs_name { Screen::Name(s) } else { Screen::Messenger(s) });
                            } />
                        }
                        .into_any(),
                    }}
                </main>
            </div>
        }
        .into_any(),
    }
}

#[component]
pub(crate) fn LangSwitcher() -> impl IntoView {
    let lang = expect_context::<RwSignal<Lang>>();
    view! {
        <nav class="lang" aria-label=move || tr(lang.get()).language>
            {Lang::ALL
                .into_iter()
                .map(|l| {
                    view! {
                        <button
                            type="button"
                            lang=l.code()
                            title=l.name()
                            aria-label=l.name()
                            class:active=move || lang.get() == l
                            aria-pressed=move || (lang.get() == l).to_string()
                            on:click=move |_| lang.set(l)
                        >
                            {l.short()}
                        </button>
                    }
                })
                .collect_view()}
        </nav>
    }
}
