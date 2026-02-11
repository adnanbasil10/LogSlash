use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json},
    routing::{get, post},
    Router,
};
use chrono::Utc;
use std::sync::Arc;

use crate::dedup::{Action, DedupEngine};
use crate::fingerprint;
use crate::metrics::Metrics;
use crate::output::OutputSink;
use crate::types::{IngestStats, LogEntry};

/// Shared application state passed to handlers.
pub struct AppState {
    pub engine: Arc<DedupEngine>,
    pub sink: Arc<Box<dyn OutputSink>>,
    pub metrics: Arc<Metrics>,
}

/// Build the Axum router.
pub fn build_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/logs", post(ingest_logs))
        .route("/health", get(health_check))
        .route("/metrics", get(prometheus_metrics))
        .layer(axum::extract::DefaultBodyLimit::max(10 * 1024 * 1024)) // 10MB limit
        .with_state(state)
}

/// GET /health — simple liveness check.
async fn health_check(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "ok",
        "service": "logslash",
        "active_buckets": state.engine.bucket_count(),
    }))
}

/// GET /metrics — Prometheus text exposition format.
async fn prometheus_metrics(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let body = state.metrics.render(state.engine.bucket_count());
    (
        StatusCode::OK,
        [("content-type", "text/plain; version=0.0.4; charset=utf-8")],
        body,
    )
}

/// POST /logs — accepts JSON array or plaintext log lines.
async fn ingest_logs(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<IngestStats>, StatusCode> {
    let content_type = headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("text/plain");

    let entries = if content_type.contains("application/json") {
        parse_json_body(&body)?
    } else {
        parse_plaintext_body(&body)?
    };

    let received = entries.len();
    let mut passed = 0usize;
    let mut dropped = 0usize;

    for entry in &entries {
        match state.engine.process(entry) {
            Action::Pass(filtered) => {
                state.sink.send(&filtered);
                passed += 1;
            }
            Action::Drop => {
                dropped += 1;
            }
        }
    }

    // Update global metrics.
    state
        .metrics
        .record_batch(received as u64, passed as u64, dropped as u64);

    tracing::debug!(received, passed, dropped, "Batch processed");

    Ok(Json(IngestStats {
        received,
        passed,
        dropped,
    }))
}

/// Parse a JSON body. Accepts either an array of LogEntry objects or a single LogEntry.
fn parse_json_body(body: &[u8]) -> Result<Vec<LogEntry>, StatusCode> {
    // Try as array first, then as single object.
    if let Ok(entries) = serde_json::from_slice::<Vec<LogEntry>>(body) {
        let entries = entries
            .into_iter()
            .map(|mut e| {
                e.received_at = Utc::now();
                e
            })
            .collect();
        return Ok(entries);
    }

    if let Ok(entry) = serde_json::from_slice::<LogEntry>(body) {
        let mut entry = entry;
        entry.received_at = Utc::now();
        return Ok(vec![entry]);
    }

    Err(StatusCode::BAD_REQUEST)
}

/// Parse a plaintext body — one log per line.
fn parse_plaintext_body(body: &[u8]) -> Result<Vec<LogEntry>, StatusCode> {
    let text = std::str::from_utf8(body).map_err(|_| StatusCode::BAD_REQUEST)?;

    let entries: Vec<LogEntry> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let level = fingerprint::extract_level(line);
            LogEntry {
                message: line.to_string(),
                level,
                received_at: Utc::now(),
            }
        })
        .collect();

    Ok(entries)
}
