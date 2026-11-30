//! Suhbat server: HTTP API + WebSockets + static frontend files.
//!
//! Settings (environment variables):
//!   SUHBAT_ADDR    listen address        (default 127.0.0.1:3000,
//!                  or 0.0.0.0:$PORT when a hosting platform sets PORT)
//!   SUHBAT_DB      SQLite database file  (default suhbat.db)
//!   SUHBAT_STATIC  built frontend folder (default frontend/dist)
//!   SUHBAT_DEMO    "0" to stop returning login codes to the client (default on)

mod api;
mod codes;
mod db;
mod hub;
mod ws;

use std::sync::{Arc, Mutex};

use axum::http::{Method, header};
use axum::routing::get;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "backend=info,tower_http=warn".into()),
        )
        .init();

    // Hosting platforms (Render, Fly, …) tell the app which port to use via PORT.
    let default_addr = match std::env::var("PORT") {
        Ok(port) => format!("0.0.0.0:{port}"),
        Err(_) => "127.0.0.1:3000".to_string(),
    };
    let addr = env_or("SUHBAT_ADDR", &default_addr);
    let db_path = env_or("SUHBAT_DB", "suhbat.db");
    let static_dir = env_or("SUHBAT_STATIC", "frontend/dist");
    let demo_mode = env_or("SUHBAT_DEMO", "1") != "0";

    let db = db::Db::open(&db_path).unwrap_or_else(|e| panic!("cannot open database {db_path}: {e}"));
    let state = api::AppState {
        db: Arc::new(db),
        hub: Arc::default(),
        codes: Arc::new(Mutex::default()),
        demo_mode,
    };

    // Serves the built frontend; unknown paths fall back to index.html.
    let frontend =
        ServeDir::new(&static_dir).fallback(ServeFile::new(format!("{static_dir}/index.html")));

    // The website may be hosted elsewhere (e.g. Vercel). Allowing any origin is
    // safe here because logins use a Bearer token, not cookies: another site
    // can't make requests on a user's behalf without already having the token.
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE]);

    let app = api::routes()
        .route("/ws", get(ws::handler))
        .route("/health", get(|| async { "ok" }))
        .fallback_service(frontend)
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .unwrap_or_else(|e| panic!("cannot listen on {addr}: {e}"));
    tracing::info!("🚀 Suhbat server on http://{addr} (demo mode: {demo_mode})");
    axum::serve(listener, app).await.expect("server error");
}
