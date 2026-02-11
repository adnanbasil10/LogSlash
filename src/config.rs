use clap::Parser;

/// LogSlash — The Pre-Ingestion Log Firewall
///
/// A lightweight log filtering proxy that reduces observability ingestion costs
/// via fingerprinting, deduplication, and rate-based suppression.
#[derive(Parser, Debug, Clone)]
#[command(name = "logslash", version, about)]
pub struct AppConfig {
    /// Maximum duplicate log count per window before suppression kicks in.
    #[arg(long, default_value_t = 100)]
    pub threshold: u64,

    /// Sliding window duration in seconds.
    #[arg(long, default_value_t = 60)]
    pub window: u64,

    /// Optional HTTP endpoint to forward filtered logs to.
    /// If not set, filtered logs are printed to stdout.
    #[arg(long)]
    pub output_url: Option<String>,

    /// Port to listen on.
    #[arg(long, default_value_t = 3100)]
    pub port: u16,
}
