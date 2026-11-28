use std::collections::HashMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// Parsed plugin `rateLimit` policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConcurrentRateSpec {
    pub max_concurrency: usize,
    pub window_requests: usize,
    pub window_ms: u64,
}

/// Parses `rateLimit` into a rate-limit specification.
///
/// Supports both `"requests/millis"` (e.g. `"10/1000"`) and pure millisecond
/// interval (e.g. `"200"`, meaning 1 request per 200ms). Returns `None` when
/// unset, `"0"`, or invalid.
pub fn parse_concurrent_rate(concurrent_rate: Option<&str>) -> Option<ConcurrentRateSpec> {
    let raw = concurrent_rate?.trim();
    if raw.is_empty() || raw == "0" {
        return None;
    }
    if let Some((req_part, ms_part)) = raw.split_once('/') {
        let max_requests = req_part.trim().parse::<usize>().ok()?;
        let window_ms = ms_part.trim().parse::<u64>().ok()?;
        if max_requests == 0 || window_ms == 0 {
            return None;
        }
        return Some(ConcurrentRateSpec {
            max_concurrency: max_requests.clamp(1, 16),
            window_requests: max_requests,
            window_ms,
        });
    }
    let interval_ms = raw.parse::<u64>().ok()?;
    if interval_ms == 0 {
        return None;
    }
    Some(ConcurrentRateSpec {
        max_concurrency: 1,
        window_requests: 1,
        window_ms: interval_ms,
    })
}

/// Persisted per-plugin runtime state (cookies, KV storage cache, user settings, and auth generation epoch).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceRuntimeState {
    #[serde(default)]
    pub cookies: HashMap<String, String>,
    #[serde(default)]
    pub cache: HashMap<String, String>,
    #[serde(default)]
    pub settings: HashMap<String, serde_json::Value>,
    #[serde(default)]
    pub auth_epoch: u64,
    #[serde(default)]
    pub logout_epoch: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExecutionDiagnostics {
    pub toasts: Vec<String>,
    pub logs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct SourceCallOutput<T> {
    pub data: T,
    pub state: SourceRuntimeState,
    pub diagnostics: ExecutionDiagnostics,
}

#[derive(Debug, Clone)]
pub struct SourceCallError {
    pub message: String,
    pub diagnostics: ExecutionDiagnostics,
}

impl SourceCallError {
    pub fn new(message: impl Into<String>, diagnostics: ExecutionDiagnostics) -> Self {
        Self {
            message: message.into(),
            diagnostics,
        }
    }
}

impl fmt::Display for SourceCallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for SourceCallError {}

impl From<SourceCallError> for String {
    fn from(value: SourceCallError) -> Self {
        value.message
    }
}

/// Domain-agnostic plugin metadata passed to the QuickJS execution context.
#[derive(Debug, Clone, Default)]
pub struct SourceMetadata {
    pub source_name: String,
    pub source_url: String,
    pub header: Option<String>,
    pub enabled_cookie_jar: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_concurrent_rate_supports_ratio_and_interval_formats() {
        assert_eq!(
            parse_concurrent_rate(Some("10/1000")),
            Some(ConcurrentRateSpec {
                max_concurrency: 10,
                window_requests: 10,
                window_ms: 1000,
            })
        );
        assert_eq!(
            parse_concurrent_rate(Some("200")),
            Some(ConcurrentRateSpec {
                max_concurrency: 1,
                window_requests: 1,
                window_ms: 200,
            })
        );
        assert_eq!(parse_concurrent_rate(Some("0")), None);
        assert_eq!(parse_concurrent_rate(Some("0/1000")), None);
        assert_eq!(parse_concurrent_rate(Some("10/0")), None);
        assert_eq!(parse_concurrent_rate(None), None);
        assert_eq!(
            parse_concurrent_rate(Some("50/1000")),
            Some(ConcurrentRateSpec {
                max_concurrency: 16,
                window_requests: 50,
                window_ms: 1000,
            })
        );
    }
}
