//! Two-step login: phone number, then the SMS confirmation code.
//!
//! There is no backend yet, so the SMS is simulated and the code is
//! always DEMO_CODE. A later step moves this check to the Rust server.

use std::time::Duration;

use leptos::ev::SubmitEvent;
use leptos::prelude::*;

use crate::i18n::{tr, Lang};
use crate::phone;

pub const DEMO_CODE: &str = "123456";
const RESEND_SECONDS: u32 = 60;

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Phone,
    Code,
}

#[component]
pub fn Login(
    /// Called with the 9 local digits once the code is confirmed.
    #[prop(into)]
    on_success: Callback<String>,
) -> impl IntoView {
    let lang = expect_context::<RwSignal<Lang>>();
    let t = move || tr(lang.get());

    let step = RwSignal::new(Step::Phone);
    let digits = RwSignal::new(String::new());
    let phone_error = RwSignal::new(false);
    let code = RwSignal::new(String::new());
    let code_error = RwSignal::new(false);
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

    let submit_phone = move |ev: SubmitEvent| {
        ev.prevent_default();
        if phone::is_valid(&digits.get_untracked()) {
            phone_error.set(false);
            code.set(String::new());
            code_error.set(false);
            seconds_left.set(RESEND_SECONDS);
            step.set(Step::Code);
        } else {
            phone_error.set(true);
        }
    };

    let submit_code = move |ev: SubmitEvent| {
        ev.prevent_default();
        if code.get_untracked() == DEMO_CODE {
            on_success.run(digits.get_untracked());
        } else {
            code_error.set(true);
            code.set(String::new());
        }
    };

    view! {
        <section class="card">
            {move || match step.get() {
                Step::Phone => view! {
                    <form on:submit=submit_phone novalidate=true>
                        <h1>{move || t().phone_title}</h1>
                        <p class="muted">{move || t().phone_hint}</p>

                        <label for="phone" class="label">{move || t().phone_label}</label>
                        <div class="phone-field" class:invalid=move || phone_error.get()>
                            <span class="prefix" aria-hidden="true">"+998"</span>
                            <input
                                id="phone"
                                node_ref=phone_input
                                type="tel"
                                inputmode="numeric"
                                autocomplete="tel-national"
                                placeholder="90 123 45 67"
                                aria-invalid=move || phone_error.get().to_string()
                                prop:value=move || phone::format_local(&digits.get())
                                on:input=move |ev| {
                                    digits.set(phone::normalize(&event_target_value(&ev)));
                                    phone_error.set(false);
                                }
                            />
                        </div>
                        <Show when=move || phone_error.get()>
                            <p class="error" role="alert">{move || t().invalid_phone}</p>
                        </Show>

                        <button class="btn" type="submit" disabled=move || digits.get().len() < 9>
                            {move || t().continue_}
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
                        <p class="demo">{move || t().demo_hint}</p>

                        <label for="code" class="label">{move || t().code_label}</label>
                        <input
                            id="code"
                            node_ref=code_input
                            class="code-input"
                            class:invalid=move || code_error.get()
                            type="text"
                            inputmode="numeric"
                            autocomplete="one-time-code"
                            maxlength="6"
                            placeholder="••••••"
                            aria-invalid=move || code_error.get().to_string()
                            prop:value=move || code.get()
                            on:input=move |ev| {
                                let v: String = phone::digits_only(&event_target_value(&ev))
                                    .chars()
                                    .take(6)
                                    .collect();
                                code.set(v);
                                code_error.set(false);
                            }
                        />
                        <Show when=move || code_error.get()>
                            <p class="error" role="alert">{move || t().wrong_code}</p>
                        </Show>

                        <button class="btn" type="submit" disabled=move || code.get().len() < 6>
                            {move || t().verify}
                        </button>

                        <div class="row">
                            <button type="button" class="link" on:click=move |_| step.set(Step::Phone)>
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
                                            on:click=move |_| seconds_left.set(RESEND_SECONDS)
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
