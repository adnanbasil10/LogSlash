use std::sync::atomic::{AtomicU64, Ordering};

/// Global metrics counters for LogSlash.
///
/// All counters use relaxed ordering — we prioritize throughput over
/// strict cross-thread visibility guarantees. Prometheus scrapes are
/// periodic, so eventual consistency is acceptable.
pub struct Metrics {
    pub received_total: AtomicU64,
    pub passed_total: AtomicU64,
    pub dropped_total: AtomicU64,
}

impl Metrics {
    pub fn new() -> Self {
        Self {
            received_total: AtomicU64::new(0),
            passed_total: AtomicU64::new(0),
            dropped_total: AtomicU64::new(0),
        }
    }

    /// Increment counters after processing a batch.
    pub fn record_batch(&self, received: u64, passed: u64, dropped: u64) {
        self.received_total.fetch_add(received, Ordering::Relaxed);
        self.passed_total.fetch_add(passed, Ordering::Relaxed);
        self.dropped_total.fetch_add(dropped, Ordering::Relaxed);
    }

    /// Render metrics in Prometheus text exposition format.
    pub fn render(&self, active_buckets: usize) -> String {
        let received = self.received_total.load(Ordering::Relaxed);
        let passed = self.passed_total.load(Ordering::Relaxed);
        let dropped = self.dropped_total.load(Ordering::Relaxed);
        let ratio = if received > 0 {
            dropped as f64 / received as f64
        } else {
            0.0
        };

        format!(
            "\
# HELP logslash_received_total Total number of log lines received.
# TYPE logslash_received_total counter
logslash_received_total {}

# HELP logslash_passed_total Total number of log lines forwarded.
# TYPE logslash_passed_total counter
logslash_passed_total {}

# HELP logslash_dropped_total Total number of log lines suppressed.
# TYPE logslash_dropped_total counter
logslash_dropped_total {}

# HELP logslash_reduction_ratio Ratio of dropped to received logs (0.0–1.0).
# TYPE logslash_reduction_ratio gauge
logslash_reduction_ratio {:.4}

# HELP logslash_active_buckets Number of active fingerprint buckets.
# TYPE logslash_active_buckets gauge
logslash_active_buckets {}
",
            received, passed, dropped, ratio, active_buckets
        )
    }
}
