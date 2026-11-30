mod chat;
mod i18n;
mod login;
mod messenger;
mod phone;

use leptos::prelude::*;

use i18n::{tr, Lang};
use login::Login;
use messenger::Messenger;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(App);
}

#[component]
fn App() -> impl IntoView {
    let lang = RwSignal::new(Lang::load());
    Effect::new(move |_| lang.get().apply());
    provide_context(lang);

    // The logged-in user's phone number (9 local digits), if any.
    let user = RwSignal::new(None::<String>);

    move || match user.get() {
        None => view! {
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
                    <Login on_success=move |p: String| user.set(Some(p)) />
                </main>
            </div>
        }
        .into_any(),
        Some(p) => view! { <Messenger phone=p on_logout=move |_| user.set(None) /> }.into_any(),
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
