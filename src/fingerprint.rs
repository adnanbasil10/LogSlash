use fnv::FnvHasher;
use std::hash::Hasher;

use crate::types::LogLevel;

/// Normalize a log message by stripping volatile tokens so that structurally
/// identical messages produce the same fingerprint.
///
/// Strips: ISO-8601 timestamps, UUIDs, IPv4 addresses, hex strings, numbers.
pub fn normalize(message: &str) -> String {
    let mut result = String::with_capacity(message.len());
    let chars: Vec<char> = message.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        let ch = chars[i];

        // Skip runs of hex digits that look like UUIDs or hex tokens (8+ chars)
        if ch.is_ascii_hexdigit() {
            let start = i;
            while i < len && (chars[i].is_ascii_hexdigit() || chars[i] == '-') {
                i += 1;
            }
            let token_len = i - start;
            if token_len >= 8 {
                result.push_str("<ID>");
            } else {
                // Short hex — might just be a small number, replace with <N>
                result.push_str("<N>");
            }
            continue;
        }

        // Skip pure numeric runs (including decimals)
        if ch.is_ascii_digit() {
            while i < len && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            result.push_str("<N>");
            continue;
        }

        result.push(ch);
        i += 1;
    }

    result
}

/// Compute a fast FNV-1a 64-bit hash of the normalized message.
pub fn fingerprint(normalized: &str) -> u64 {
    let mut hasher = FnvHasher::default();
    hasher.write(normalized.as_bytes());
    hasher.finish()
}

/// Extract the log level from a raw message string.
/// Looks for common level prefixes at the start of the line.
pub fn extract_level(message: &str) -> LogLevel {
    let upper = message.trim_start();
    if upper.starts_with("ERROR") || upper.starts_with("[ERROR]") || upper.starts_with("error") {
        LogLevel::Error
    } else if upper.starts_with("WARN") || upper.starts_with("[WARN]") || upper.starts_with("warn")
    {
        LogLevel::Warn
    } else if upper.starts_with("DEBUG")
        || upper.starts_with("[DEBUG]")
        || upper.starts_with("debug")
    {
        LogLevel::Debug
    } else {
        LogLevel::Info
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_strips_numbers() {
        let raw = "Connection timeout after 3500ms on port 5432";
        let norm = normalize(raw);
        assert!(!norm.contains("3500"));
        assert!(!norm.contains("5432"));
    }

    #[test]
    fn test_normalize_strips_uuids() {
        let raw = "Request 550e8400-e29b-41d4-a716-446655440000 failed";
        let norm = normalize(raw);
        assert!(norm.contains("<ID>"));
        assert!(!norm.contains("550e8400"));
    }

    #[test]
    fn test_same_pattern_same_fingerprint() {
        let a = normalize("Timeout after 100ms on host 10.0.0.1");
        let b = normalize("Timeout after 250ms on host 10.0.0.2");
        assert_eq!(fingerprint(&a), fingerprint(&b));
    }

    #[test]
    fn test_different_pattern_different_fingerprint() {
        let a = normalize("Connection timeout");
        let b = normalize("Disk full on volume");
        assert_ne!(fingerprint(&a), fingerprint(&b));
    }

    #[test]
    fn test_extract_level() {
        assert_eq!(extract_level("ERROR disk full"), LogLevel::Error);
        assert_eq!(extract_level("WARN memory low"), LogLevel::Warn);
        assert_eq!(extract_level("DEBUG trace x"), LogLevel::Debug);
        assert_eq!(extract_level("some info line"), LogLevel::Info);
    }
}
