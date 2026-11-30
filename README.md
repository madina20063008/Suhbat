# Suhbat

**Fast, secure and simple messaging — built entirely in Rust.**
*Tez, xavfsiz va qulay muloqot.*

Suhbat ("conversation" in Uzbek) is a real-time chat web app. The frontend is written in Rust with [Leptos](https://leptos.dev) and compiled to WebAssembly, so it runs in any browser without JavaScript frameworks.

## Features (so far)

- 📱 **Phone-number login** with an SMS confirmation code (simulated for now; code `123456`)
- 🇺🇿 **Three languages:** Uzbek (Latin), Uzbek (Cyrillic) and Russian, switchable at any time and remembered between visits
- ✅ **Smart phone input:** formats as you type (`90 123 45 67`), accepts pasted `+998…` numbers, checks operator codes
- ⏱️ **Resend countdown** before a new code can be requested
- 🌙 **Automatic dark mode** and a mobile-first layout
- ♿ **Accessibility:** proper labels, `aria` attributes, keyboard focus and `<html lang>` updates
- 💬 **Messenger UI:** chat list with search, unread badges and online status; chat window with message bubbles, sent ✓ / read ✓✓ ticks and a "typing…" indicator
- 🤖 **Simulated replies** (until the backend exists): your message gets read, the other person "types", then answers
- 📲 **Responsive layout:** list and chat side by side on desktop, one at a time with a back button on phones
- 🧪 **Unit tests** for phone validation, translations and chat logic

## Roadmap

- [x] Step 1 — Multilingual phone login
- [x] Step 2 — Chat list and chat window
- [ ] Step 3 — Rust backend (axum) with real-time WebSocket messages
- [ ] Step 4 — Groups, online status, "typing…" indicator
- [ ] Step 5 — Images and files
- [ ] Step 6 — Deploy with a live demo link

## Run it locally

```bash
# one-time setup
rustup target add wasm32-unknown-unknown
cargo install trunk --locked

# start the dev server at http://localhost:8080
trunk serve

# run the tests
cargo test
```

## Project structure

```
src/
  main.rs       App and language switcher
  login.rs      Two-step login (phone → SMS code)
  messenger.rs  Chat list, chat window, message sending
  chat.rs       Chat data model and logic (+ tests)
  phone.rs      Uzbek phone number cleaning, formatting, validation (+ tests)
  i18n.rs       Translations for uz-Latn, uz-Cyrl and ru (+ tests)
index.html  Page shell used by Trunk
style.css   Mobile-first styles with dark mode
```
