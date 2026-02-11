use tracing::error;

use crate::types::FilteredLog;

/// Trait for output sinks — where filtered logs go after dedup.
pub trait OutputSink: Send + Sync {
    fn send(&self, log: &FilteredLog);
}

/// Prints filtered logs as JSON to stdout.
pub struct StdoutSink;

impl OutputSink for StdoutSink {
    fn send(&self, log: &FilteredLog) {
        match serde_json::to_string(log) {
            Ok(json) => println!("{}", json),
            Err(e) => error!("Failed to serialize log: {}", e),
        }
    }
}

/// Forwards filtered logs as JSON to a remote HTTP endpoint.
pub struct HttpSink {
    client: reqwest::Client,
    url: String,
}

impl HttpSink {
    pub fn new(url: String) -> Self {
        Self {
            client: reqwest::Client::new(),
            url,
        }
    }
}

impl OutputSink for HttpSink {
    fn send(&self, log: &FilteredLog) {
        // Fire-and-forget: spawn a task to POST asynchronously.
        let client = self.client.clone();
        let url = self.url.clone();
        let body = match serde_json::to_string(log) {
            Ok(json) => json,
            Err(e) => {
                error!("Failed to serialize log for HTTP sink: {}", e);
                return;
            }
        };

        tokio::spawn(async move {
            match client
                .post(&url)
                .header("Content-Type", "application/json")
                .body(body)
                .send()
                .await
            {
                Ok(resp) => {
                    if !resp.status().is_success() {
                        error!(
                            status = %resp.status(),
                            "Output target returned non-success status"
                        );
                    }
                }
                Err(e) => {
                    error!(error = %e, "Failed to forward log to output target");
                }
            }
        });
    }
}

/// Create the appropriate output sink based on configuration.
pub fn create_sink(output_url: Option<String>) -> Box<dyn OutputSink> {
    match output_url {
        Some(url) => {
            tracing::info!(url = %url, "Forwarding filtered logs to HTTP target");
            Box::new(HttpSink::new(url))
        }
        None => {
            tracing::info!("Outputting filtered logs to stdout");
            Box::new(StdoutSink)
        }
    }
}
