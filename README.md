# Suhbat

**Fast, secure and simple real-time messaging — built entirely in Rust.**
*Tez, xavfsiz va qulay muloqot.*

**🌐 Live demo: [suhbat-6mgn.vercel.app](https://suhbat-6mgn.vercel.app/)**: log in with any Uzbek mobile number; in demo mode the code is shown on screen. Open it in two browsers with two numbers to chat with yourself. The free server sleeps when idle, so the first login can take about a minute.

Suhbat ("conversation" in Uzbek) is a full-stack messenger. The browser app is written in Rust with [Leptos](https://leptos.dev) and compiled to WebAssembly; the server is Rust with [axum](https://github.com/tokio-rs/axum), WebSockets and SQLite. Both sides share one crate of types, so their JSON can never drift apart.

## Features

**Messaging**
- 💬 **Real-time chat over WebSockets:** messages appear instantly on the other side, no refresh
- ✓✓ **Read receipts**, live **"typing…"** indicator and **online / offline** status
- ➕ **Start a chat** with any registered user by phone number
- 🗑️ **Delete a chat** just for yourself (it comes back, empty, if a new message arrives) or for both people, live on both screens
- 🔍 Search chats by name or number; unread counters; chats sorted by latest activity
- 🔄 **Automatic reconnect** with back-off, and catch-up on anything missed while offline
- 🖥️ Multiple tabs/devices per user stay in sync

**Login and accounts**
- 📱 **Phone number + one-time code**, as used by Uzbek services; new users choose a display name
- 🔐 Session tokens, kept across page reloads

**For users in Uzbekistan**
- 🇺🇿 **Uzbek (Latin), Uzbek (Cyrillic) and Russian**, switchable at any time
- 📲 Mobile-first responsive layout, dark mode, small WebAssembly bundle for slow connections
- ♿ Accessible: labels, `aria` attributes, keyboard focus, `<html lang>` updates

## Security

| Threat | Protection |
| --- | --- |
| Guessing login codes | Random 6-digit codes, 5-minute expiry, 5 wrong attempts burn the code, single use, constant-time comparison |
| SMS flooding | One code per number per minute |
| Stolen database | Only SHA-256 hashes of session tokens are stored |
| Token leaking in logs | WebSocket token is sent inside the socket, not in the URL |
| Reading other people's chats | Every chat request checks membership; outsiders get "not found" |
| SQL injection | All queries use bound parameters |
| XSS | Message text is rendered as text, never as HTML |
| Message flooding | Per-connection rate limit; size limits on messages and frames |
| Internal errors | Details go to the server log only; clients get a short error code |

## Architecture

```
┌──────────── Browser (Rust → WebAssembly) ────────────┐
│  Leptos UI  ──HTTP──▶  /api/…   (login, chats, history)│
│             ◀──WS──▶  /ws      (live events)          │
└───────────────────────────┬──────────────────────────┘
                            │  JSON types from `shared`
┌───────────────────────────▼──────────────────────────┐
│  axum server                                          │
│   api.rs   HTTP endpoints + auth          codes.rs    │
│   ws.rs    WebSocket protocol             hub.rs      │
│   db.rs    SQLite (users, sessions, chats, messages)  │
└───────────────────────────────────────────────────────┘
```

```
shared/     Types and validation used by both sides (+ tests)
  lib.rs      Data types, HTTP bodies, WebSocket protocol
  phone.rs    Uzbek phone number cleaning, formatting, validation
backend/    The server
  main.rs     Startup, configuration, routing, static files
  api.rs      HTTP endpoints, errors, Bearer-token auth
  ws.rs       WebSocket: auth handshake, send / typing / read events
  hub.rs      Who is connected; delivers events to every open tab (+ tests)
  codes.rs    One-time login codes with expiry and attempt limits (+ tests)
  db.rs       SQLite storage (+ tests)
frontend/   The browser app
  main.rs       App shell, session restore, language switcher
  login.rs      Phone → code → name screens
  messenger.rs  Chat list, chat window, WebSocket connection
  chat.rs       Client-side chat state and event handling (+ tests)
  api.rs        HTTP client and saved token
  i18n.rs       Translations (+ tests)
```

## Run it locally

One-time setup:

```bash
rustup target add wasm32-unknown-unknown
cargo install trunk --locked
```

Start the server (terminal 1):

```bash
cargo run -p backend
```

Start the frontend with live reload (terminal 2), then open http://localhost:8080:

```bash
cd frontend && trunk serve
```

To try a conversation, log in with two different numbers in two browsers (or a normal and a private window). There is no SMS gateway yet, so in **demo mode** the login code is shown on screen and printed in the server log.

Run all tests:

```bash
cargo test --workspace
```

### Configuration

| Variable | Default | Meaning |
| --- | --- | --- |
| `SUHBAT_ADDR` | `127.0.0.1:3000` | Address the server listens on |
| `SUHBAT_DB` | `suhbat.db` | SQLite database file |
| `SUHBAT_STATIC` | `frontend/dist` | Built frontend to serve (`trunk build --release`) |
| `SUHBAT_DEMO` | `1` | Set to `0` to stop returning login codes to the client |

## Deployment

The website and the server are hosted separately:

| Part | Host | Config |
| --- | --- | --- |
| Website (static WebAssembly) | Vercel | `vercel.json`, `scripts/vercel-*.sh` |
| Server (WebSockets + SQLite) | Render | `Dockerfile`, `render.yaml` |

1. **Render:** New → Blueprint → pick this repository. Render builds the `Dockerfile` and gives the server an address such as `https://suhbat-api.onrender.com`.
2. **Vercel:** import this repository with the **Other** preset. The build script installs Trunk, then builds the site with the server address baked in (`SUHBAT_API`, defaulting to `https://suhbat-api.onrender.com`).

On Render's free plan the server sleeps after 15 minutes without visitors (the first request then takes about a minute), and the database starts empty after each restart.

## Roadmap

- [x] Step 1 — Multilingual phone login
- [x] Step 2 — Chat list and chat window
- [x] Step 3 — Rust backend with real-time WebSocket messaging
- [ ] Step 4 — Group chats
- [ ] Step 5 — Images and files
- [x] Step 6 — Deploy with a live demo link (Vercel + Render)
