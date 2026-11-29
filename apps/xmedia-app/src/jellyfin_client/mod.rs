mod http;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::RwLock;

pub(super) const JELLYFIN_AUTH_HEADER_VALUE: &str = concat!(
    "MediaBrowser Client=\"XMedia\", Device=\"XMedia App\", DeviceId=\"xmedia-app\", Version=\"",
    env!("CARGO_PKG_VERSION"),
    "\""
);
pub(super) const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
pub(super) const TEST_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JellyfinTestResult {
    pub ok: bool,
    pub latency_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JellyfinItemDto {
    pub id: String,
    pub name: String,
    /// `"movie"` or `"series"`
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overview: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub child_count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poster_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JellyfinItemsResponseDto {
    pub total: u64,
    pub items: Vec<JellyfinItemDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JellyfinEpisodeDto {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season_number: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode_number: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overview: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<u64>,
    pub stream_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JellyfinShowDetailDto {
    pub show: JellyfinItemDto,
    pub episodes: Vec<JellyfinEpisodeDto>,
}

pub type JellyfinError = crate::remote_common::RemoteClientError;

#[derive(Debug, Clone)]
pub(super) struct CachedJellyfinSession {
    pub fingerprint: [u8; 32],
    pub token: String,
    pub user_id: Option<String>,
}

pub(super) fn compute_source_fingerprint(url: &str, username: &str, password: &str) -> [u8; 32] {
    let mut sha = Sha256::new();
    sha.update(url.as_bytes());
    sha.update([0]);
    sha.update(username.as_bytes());
    sha.update([0]);
    sha.update(password.as_bytes());
    let digest = sha.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

#[derive(Clone)]
pub struct JellyfinClient {
    pub(super) secure: reqwest::Client,
    pub(super) insecure: reqwest::Client,
    pub(super) sessions: Arc<RwLock<HashMap<String, CachedJellyfinSession>>>,
}

impl JellyfinClient {
    pub fn new(secure: reqwest::Client, insecure: reqwest::Client) -> Self {
        Self {
            secure,
            insecure,
            sessions: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub(super) fn client_for(&self, allow_insecure_tls: bool) -> &reqwest::Client {
        if allow_insecure_tls {
            &self.insecure
        } else {
            &self.secure
        }
    }
}
