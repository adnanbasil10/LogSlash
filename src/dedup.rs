use chrono::Utc;
use dashmap::DashMap;
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::info;

use crate::fingerprint;
use crate::types::{AggregatedMeta, FilteredLog, LogEntry, LogLevel};

/// Tracks the state of a single fingerprint bucket within the sliding window.
#[derive(Debug, Clone)]
struct BucketEntry {
    count: u64,
    first_seen: chrono::DateTime<Utc>,
    last_seen: chrono::DateTime<Utc>,
    sample_message: String,
    sample_level: LogLevel,
    passed_first: bool,
}

/// The result of processing a single log through the dedup engine.
pub enum Action {
    /// Log should be forwarded to output.
    Pass(FilteredLog),
    /// Log was suppressed (duplicate within window).
    Drop,
}

/// Concurrent deduplication engine backed by DashMap.
pub struct DedupEngine {
    buckets: Arc<DashMap<u64, BucketEntry>>,
    threshold: u64,
    window_secs: u64,
    /// Channel for sending filtered logs to the output layer.
    tx: mpsc::UnboundedSender<FilteredLog>,
}

impl DedupEngine {
    pub fn new(threshold: u64, window_secs: u64, tx: mpsc::UnboundedSender<FilteredLog>) -> Self {
        Self {
            buckets: Arc::new(DashMap::new()),
            threshold,
            window_secs,
            tx,
        }
    }

    /// Process a single log entry through the dedup pipeline.
    pub fn process(&self, entry: &LogEntry) -> Action {
        let normalized = fingerprint::normalize(&entry.message);
        let fp = fingerprint::fingerprint(&normalized);
        let now = Utc::now();

        // Critical logs (ERROR / WARN) always pass through.
        if entry.level.is_critical() {
            let filtered = FilteredLog {
                message: entry.message.clone(),
                level: entry.level,
                timestamp: now,
                aggregated: None,
                is_anomaly: false,
            };
            return Action::Pass(filtered);
        }

        let mut is_new = false;
        let action = {
            let mut bucket = self.buckets.entry(fp).or_insert_with(|| {
                is_new = true;
                BucketEntry {
                    count: 0,
                    first_seen: now,
                    last_seen: now,
                    sample_message: entry.message.clone(),
                    sample_level: entry.level,
                    passed_first: false,
                }
            });

            let b = bucket.value_mut();

            // If outside the current window, reset.
            let elapsed = (now - b.first_seen).num_seconds().unsigned_abs();
            if elapsed > self.window_secs {
                b.count = 0;
                b.first_seen = now;
                b.passed_first = false;
                is_new = true;
            }

            b.count += 1;
            b.last_seen = now;
            b.sample_message = entry.message.clone();

            if !b.passed_first {
                b.passed_first = true;
                let filtered = FilteredLog {
                    message: entry.message.clone(),
                    level: entry.level,
                    timestamp: now,
                    aggregated: None,
                    is_anomaly: is_new,
                };
                Action::Pass(filtered)
            } else if b.count <= self.threshold {
                let filtered = FilteredLog {
                    message: entry.message.clone(),
                    level: entry.level,
                    timestamp: now,
                    aggregated: None,
                    is_anomaly: false,
                };
                Action::Pass(filtered)
            } else {
                Action::Drop
            }
        };

        action
    }

    /// Flush expired entries and emit summary logs for any that exceeded threshold.
    pub fn flush_expired(&self) {
        let now = Utc::now();
        let mut to_remove = Vec::new();

        for entry in self.buckets.iter() {
            let fp = *entry.key();
            let b = entry.value();
            let elapsed = (now - b.first_seen).num_seconds().unsigned_abs();
            if elapsed > self.window_secs {
                if b.count > self.threshold {
                    let summary = FilteredLog {
                        message: format!(
                            "[LogSlash Summary] \"{}\" repeated {} times in {}s window — suppressed",
                            b.sample_message, b.count, self.window_secs
                        ),
                        level: b.sample_level,
                        timestamp: now,
                        aggregated: Some(AggregatedMeta {
                            fingerprint: fp,
                            count: b.count,
                            first_seen: b.first_seen,
                            last_seen: b.last_seen,
                            window_seconds: self.window_secs,
                        }),
                        is_anomaly: false,
                    };
                    let _ = self.tx.send(summary);
                }
                to_remove.push(fp);
            }
        }

        if !to_remove.is_empty() {
            info!(
                flushed = to_remove.len(),
                "Flushed expired dedup buckets"
            );
            for fp in to_remove {
                self.buckets.remove(&fp);
            }
        }
    }

    /// Returns a handle to the internal bucket map for metrics/debugging.
    pub fn bucket_count(&self) -> usize {
        self.buckets.len()
    }
}

/// Spawn a background task that periodically flushes expired dedup entries.
pub fn spawn_cleanup_task(engine: Arc<DedupEngine>, interval_secs: u64) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(interval_secs));
        loop {
            interval.tick().await;
            engine.flush_expired();
        }
    });
}
