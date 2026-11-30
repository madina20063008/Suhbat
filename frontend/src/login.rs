//! Login: phone number → SMS code (checked by the server) → name for new users.

use std::time::Duration;

use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{ErrorCode, User, VerifyResponse, phone};

use crate::api::{self, Fail};
use crate::i18n::{Lang, Texts, tr};

/// The text to show for a failed request.
pub fn error_text(t: &Texts, fail: Fail) -> &'static str {
    match fail {
        Fail::Api(ErrorCode::InvalidPhone) => t.invalid_phone,
        Fail::Api(ErrorCode::WrongCode) => t.wrong_code,
        Fail::Api(ErrorCode::CodeExpired) => t.code_expired,
        Fail::Api(ErrorCode::TooManyAttempts) => t.too_many_attempts,
        Fail::Api(ErrorCode::TooManyRequests) => t.too_many_requests,
        Fail::Api(ErrorCode::NotFound) => t.user_not_found,
        Fail::Api(ErrorCode::OwnNumber) => t.own_number,
        Fail::Api(ErrorCode::InvalidInput) => t.invalid_name,
        Fail::Api(ErrorCode::Unauthorized | ErrorCode::Internal) | Fail::Network => t.network_error,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Phone,
    Code,
}

#[component]
pub fn Login(#[prop(into)] on_success: Callback<VerifyResponse>) -> impl IntoView {
    let lang = expect_context::<RwSignal<Lang>>();
    let t = move || tr(lang.get());

    let step = RwSignal::new(Step::Phone);
    let digits = RwSignal::new(String::new());
    let code = RwSignal::new(String::new());
    let error = RwSignal::new(None::<Fail>);
    let busy = RwSignal::new(false);
    let demo_code = RwSignal::new(None::<String>);
    let seconds_left = RwSignal::new(0u32);

    // `autofocus` only works on page load, so focus each step's input ourselves.
    let phone_input = NodeRef::<leptos::html::Input>::new();
    let code_input = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        if let Some(el) = phone_input.get() {
            let _ = el.focus();
        }
    });
    Effect::new(move |_| {
        if let Some(el) = code_input.get() {
            let _ = el.focus();
        }
    });

    // Countdown before "send the code again" becomes available.
    if let Ok(handle) = set_interval_with_handle(
        move || {
            if seconds_left.get_untracked() > 0 {
                seconds_left.update(|s| *s -= 1);
            }
        },
        Duration::from_secs(1),
    ) {
        on_cleanup(move || handle.clear());
    }

    // Asks the server to send a code; moves to the code step on success.
    let send_code = move || {
        let number = digits.get_untracked();
        busy.set(true);
        error.set(None);
        spawn_local(async move {
            let result = api::request_code(&number).await;
            busy.set(false);
            match result {
                Ok(resp) => {
                    demo_code.set(resp.demo_code);
                    seconds_left.set(resp.resend_after);
                    code.set(String::new());
                    step.set(Step::Code);
                }
                Err(fail) => error.set(Some(fail)),
            }
        });
    };

    let submit_phone = move |ev: SubmitEvent| {
        ev.prevent_default();
        if busy.get_untracked() {
            return;
        }
        if phone::is_valid(&digits.get_untracked()) {
            send_code();
        } else {
            error.set(Some(Fail::Api(ErrorCode::InvalidPhone)));
        }
    };

    let submit_code = move |ev: SubmitEvent| {
        ev.prevent_default();
        if busy.get_untracked() || code.get_untracked().len() < 6 {
            return;
        }
        busy.set(true);
        error.set(None);
        let (number, entered) = (digits.get_untracked(), code.get_untracked());
        spawn_local(async move {
            let result = api::verify(&number, &entered).await;
            busy.set(false);
            match result {
                Ok(resp) => on_success.run(resp),
                Err(fail) => {
                    error.set(Some(fail));
                    code.set(String::new());
                }
            }
        });
    };

    let error_view = move || {
        error.get().map(|f| view! { <p class="error" role="alert">{move || error_text(t(), f)}</p> })
    };

    view! {
        <section class="card">
            {move || match step.get() {
                Step::Phone => view! {
                    <form on:submit=submit_phone novalidate=true>
                        <h1>{move || t().phone_title}</h1>
                        <p class="muted">{move || t().phone_hint}</p>

                        <label for="phone" class="label">{move || t().phone_label}</label>
                        <div class="phone-field" class:invalid=move || error.get().is_some()>
                            <span class="prefix" aria-hidden="true">"+998"</span>
                            <input
                                id="phone"
                                node_ref=phone_input
                                type="tel"
                                inputmode="numeric"
                                autocomplete="tel-national"
                                placeholder="90 123 45 67"
                                aria-invalid=move || error.get().is_some().to_string()
                                prop:value=move || phone::format_local(&digits.get())
                                on:input=move |ev| {
                                    digits.set(phone::normalize(&event_target_value(&ev)));
                                    error.set(None);
                                }
                            />
                        </div>
                        {error_view}

                        <button
                            class="btn"
                            type="submit"
                            disabled=move || busy.get() || digits.get().len() < 9
                        >
                            {move || if busy.get() { t().loading } else { t().continue_ }}
                        </button>
                    </form>
                }
                .into_any(),

                Step::Code => view! {
                    <form on:submit=submit_code novalidate=true>
                        <h1>{move || t().code_title}</h1>
                        <p class="muted">
                            {move || t().code_sent_to}
                            <br />
                            <strong>{move || phone::format_international(&digits.get())}</strong>
                        </p>
                        {move || {
                            demo_code
                                .get()
                                .map(|c| view! { <p class="demo">{move || (t().demo_hint)(&c)}</p> })
                        }}

                        <label for="code" class="label">{move || t().code_label}</label>
                        <input
                            id="code"
                            node_ref=code_input
                            class="code-input"
                            class:invalid=move || error.get().is_some()
                            type="text"
                            inputmode="numeric"
                            autocomplete="one-time-code"
                            maxlength="6"
                            placeholder="••••••"
                            aria-invalid=move || error.get().is_some().to_string()
                            prop:value=move || code.get()
                            on:input=move |ev| {
                                let v: String = phone::digits_only(&event_target_value(&ev))
                                    .chars()
                                    .take(6)
                                    .collect();
                                code.set(v);
                                error.set(None);
                            }
                        />
                        {error_view}

                        <button
                            class="btn"
                            type="submit"
                            disabled=move || busy.get() || code.get().len() < 6
                        >
                            {move || if busy.get() { t().loading } else { t().verify }}
                        </button>

                        <div class="row">
                            <button
                                type="button"
                                class="link"
                                on:click=move |_| {
                                    error.set(None);
                                    step.set(Step::Phone);
                                }
                            >
                                {move || t().change_number}
                            </button>
                            {move || {
                                if seconds_left.get() > 0 {
                                    view! {
                                        <span class="muted small" aria-live="polite">
                                            {(t().resend_wait)(seconds_left.get())}
                                        </span>
                                    }
                                    .into_any()
                                } else {
                                    view! {
                                        <button
                                            type="button"
                                            class="link"
                                            disabled=move || busy.get()
                                            on:click=move |_| send_code()
                                        >
                                            {move || t().resend}
                                        </button>
                                    }
                                    .into_any()
                                }
                            }}
                        </div>
                    </form>
                }
                .into_any(),
            }}
        </section>
    }
}

/// Shown once to new users so others see a name instead of a phone number.
#[component]
pub fn NameStep(token: String, #[prop(into)] on_done: Callback<User>) -> impl IntoView {
    let lang = expect_context::<RwSignal<Lang>>();
    let t = move || tr(lang.get());
    let name = RwSignal::new(String::new());
    let error = RwSignal::new(None::<Fail>);
    let busy = RwSignal::new(false);
    let input = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        if let Some(el) = input.get() {
            let _ = el.focus();
        }
    });
    let token = StoredValue::new(token);

    let submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        if busy.get_untracked() {
            return;
        }
        let Some(clean) = shared::clean_name(&name.get_untracked()) else {
            error.set(Some(Fail::Api(ErrorCode::InvalidInput)));
            return;
        };
        busy.set(true);
        spawn_local(async move {
            let result = api::set_name(&token.get_value(), &clean).await;
            busy.set(false);
            match result {
                Ok(user) => on_done.run(user),
                Err(fail) => error.set(Some(fail)),
            }
        });
    };

    view! {
        <section class="card">
            <form on:submit=submit novalidate=true>
                <h1>{move || t().name_title}</h1>
                <p class="muted">{move || t().name_hint}</p>
                <label for="name" class="label">{move || t().name_label}</label>
                <input
                    id="name"
                    class="text-input"
                    node_ref=input
                    type="text"
                    autocomplete="name"
                    maxlength="64"
                    prop:value=move || name.get()
                    on:input=move |ev| {
                        name.set(event_target_value(&ev));
                        error.set(None);
                    }
                />
                {move || {
                    error.get().map(|f| view! { <p class="error" role="alert">{move || error_text(t(), f)}</p> })
                }}
                <button class="btn" type="submit" disabled=move || busy.get() || name.get().trim().is_empty()>
                    {move || if busy.get() { t().loading } else { t().save }}
                </button>
            </form>
        </section>
    }
}
