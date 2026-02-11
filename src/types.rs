use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Log severity level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
}

impl LogLevel {
    /// Returns true for levels that must never be dropped.
    pub fn is_critical(&self) -> bool {
        matches!(self, LogLevel::Error | LogLevel::Warn)
    }
}

impl std::fmt::Display for LogLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LogLevel::Error => write!(f, "ERROR"),
            LogLevel::Warn => write!(f, "WARN"),
            LogLevel::Info => write!(f, "INFO"),
            LogLevel::Debug => write!(f, "DEBUG"),
        }
    }
}

/// A raw log entry arriving from a client.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub message: String,
    #[serde(default = "default_level")]
    pub level: LogLevel,
    #[serde(skip_deserializing, default = "Utc::now")]
    pub received_at: DateTime<Utc>,
}

fn default_level() -> LogLevel {
    LogLevel::Info
}

/// Metadata aggregated for deduplicated logs.
#[derive(Debug, Clone, Serialize)]
pub struct AggregatedMeta {
    pub fingerprint: u64,
    pub count: u64,
    pub first_seen: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
    pub window_seconds: u64,
}

/// A log that has passed through the filtering pipeline and is ready for output.
#[derive(Debug, Clone, Serialize)]
pub struct FilteredLog {
    pub message: String,
    pub level: LogLevel,
    pub timestamp: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aggregated: Option<AggregatedMeta>,
    pub is_anomaly: bool,
}

/// Stats returned to the HTTP caller after processing a batch.
#[derive(Debug, Serialize)]
pub struct IngestStats {
    pub received: usize,
    pub passed: usize,
    pub dropped: usize,
}
