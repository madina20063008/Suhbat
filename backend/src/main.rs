//! Suhbat server: HTTP API + WebSockets + static frontend files.
//!
//! Settings (environment variables):
//!   SUHBAT_ADDR    listen address        (default 127.0.0.1:3000)
//!   SUHBAT_DB      SQLite database file  (default suhbat.db)
//!   SUHBAT_STATIC  built frontend folder (default frontend/dist)
//!   SUHBAT_DEMO    "0" to stop returning login codes to the client (default on)

mod api;
mod codes;
mod db;
mod hub;
mod ws;

use std::sync::{Arc, Mutex};

use axum::routing::get;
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

    let addr = env_or("SUHBAT_ADDR", "127.0.0.1:3000");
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

    let app = api::routes()
        .route("/ws", get(ws::handler))
        .fallback_service(frontend)
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .unwrap_or_else(|e| panic!("cannot listen on {addr}: {e}"));
    tracing::info!("🚀 Suhbat server on http://{addr} (demo mode: {demo_mode})");
    axum::serve(listener, app).await.expect("server error");
}
