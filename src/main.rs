mod config;
mod dedup;
mod fingerprint;
mod metrics;
mod output;
mod server;
mod types;

use clap::Parser;
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::info;

use config::AppConfig;
use dedup::DedupEngine;
use output::create_sink;
use server::{build_router, AppState};

#[tokio::main]
async fn main() {
    // Initialize structured logging.
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_target(false)
        .init();

    // Parse CLI configuration.
    let config = AppConfig::parse();
    info!(
        threshold = config.threshold,
        window = config.window,
        port = config.port,
        output_url = ?config.output_url,
        "Starting LogSlash"
    );

    // Create the output sink.
    let sink: Arc<Box<dyn output::OutputSink>> =
        Arc::new(create_sink(config.output_url.clone()));

    // Create a channel for summary logs emitted by the dedup flush.
    let (tx, mut rx) = mpsc::unbounded_channel::<types::FilteredLog>();

    // Build the dedup engine.
    let engine = Arc::new(DedupEngine::new(config.threshold, config.window, tx));

    // Spawn the background cleanup task (runs every 10 seconds).
    dedup::spawn_cleanup_task(Arc::clone(&engine), 10);

    // Spawn a task to drain summary logs from the flush channel.
    let sink_clone = Arc::clone(&sink);
    tokio::spawn(async move {
        while let Some(summary_log) = rx.recv().await {
            sink_clone.send(&summary_log);
        }
    });

    // Create global metrics.
    let metrics = Arc::new(metrics::Metrics::new());

    // Build the HTTP server.
    let state = Arc::new(AppState {
        engine,
        sink,
        metrics,
    });
    let app = build_router(state);

    let addr = format!("0.0.0.0:{}", config.port);
    info!(addr = %addr, "LogSlash listening");

    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .expect("Failed to bind to address");

    axum::serve(listener, app)
        .await
        .expect("Server error");
}
