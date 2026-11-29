use std::time::Instant;

use axum::body::Body;
use axum::http::header::{
    ACCEPT_RANGES, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, ETAG,
    IF_RANGE, LAST_MODIFIED, RANGE,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;
use serde_json::{Value, json};
use url::Url;

use super::{
    CachedJellyfinSession, JELLYFIN_AUTH_HEADER_VALUE, JellyfinClient, JellyfinEpisodeDto,
    JellyfinError, JellyfinItemDto, JellyfinItemsResponseDto, JellyfinShowDetailDto,
    JellyfinTestResult, REQUEST_TIMEOUT, TEST_TIMEOUT, compute_source_fingerprint,
};
use crate::opds_client::{
    MAX_IMAGE_BYTES, MAX_METADATA_BYTES, ReadLimitError, SniffImageError,
    apply_proxy_security_headers, build_sniffed_raster_image_response,
    is_disallowed_non_raster_header, is_safe_raster_image_content_type, read_response_text_limited,
};
use crate::remote_sources::{RemoteSource, normalize_remote_url};

const TICKS_PER_SECOND: u64 = 10_000_000;

fn validate_jellyfin_id<'a>(raw: &'a str, label: &'static str) -> Result<&'a str, JellyfinError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 128
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(JellyfinError::BadRequest(format!(
            "Invalid Jellyfin {label} identifier"
        )));
    }
    Ok(trimmed)
}

fn clean_jellyfin_base_url(raw_url: &str) -> Result<Url, JellyfinError> {
    let normalized = normalize_remote_url(raw_url)
        .map_err(|e| JellyfinError::BadRequest(format!("Invalid Jellyfin server URL: {e}")))?;
    let mut parsed = Url::parse(&normalized)
        .map_err(|e| JellyfinError::BadRequest(format!("Invalid Jellyfin server URL: {e}")))?;
    parsed.set_query(None);
    parsed.set_fragment(None);

    let trimmed_path = parsed.path().trim_end_matches('/').to_string();
    let cleaned_path = trimmed_path
        .strip_suffix("/web/index.html")
        .or_else(|| trimmed_path.strip_suffix("/web"))
        .unwrap_or(&trimmed_path)
        .trim_end_matches('/')
        .to_string();
    parsed.set_path(&cleaned_path);
    Ok(parsed)
}

fn build_jellyfin_url(
    raw_base_url: &str,
    subpath: &str,
    query_pairs: &[(&str, String)],
) -> Result<String, JellyfinError> {
    let mut url = clean_jellyfin_base_url(raw_base_url)?;
    let base_path = url.path().trim_end_matches('/').to_string();
    let rel = subpath.trim_start_matches('/');
    let joined_path = if base_path.is_empty() {
        format!("/{rel}")
    } else {
        format!("{base_path}/{rel}")
    };
    url.set_path(&joined_path);
    if !query_pairs.is_empty() {
        let mut qp = url.query_pairs_mut();
        for (k, v) in query_pairs {
            qp.append_pair(k, v);
        }
    }
    Ok(url.to_string())
}

fn ticks_to_secs(val: Option<&Value>) -> Option<u64> {
    val.and_then(Value::as_u64)
        .filter(|&t| t > 0)
        .map(|t| t / TICKS_PER_SECOND)
}

fn has_primary_image(item: &Value) -> bool {
    if item
        .get("ImageTags")
        .and_then(|tags| tags.get("Primary"))
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty())
    {
        return true;
    }
    item.get("PrimaryImageTag")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty())
}

fn parse_jellyfin_item(source_id: &str, item: &Value) -> Option<JellyfinItemDto> {
    let id = item.get("Id")?.as_str()?.trim();
    if id.is_empty() || validate_jellyfin_id(id, "item").is_err() {
        return None;
    }
    let name = item
        .get("Name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Untitled")
        .to_string();
    let raw_type = item
        .get("Type")
        .and_then(Value::as_str)
        .unwrap_or("Movie")
        .trim();
    let kind = if raw_type.eq_ignore_ascii_case("Series") {
        "series".to_string()
    } else {
        "movie".to_string()
    };
    let year = item
        .get("ProductionYear")
        .and_then(Value::as_i64)
        .and_then(|v| i32::try_from(v).ok());
    let overview = item
        .get("Overview")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let duration_secs = ticks_to_secs(item.get("RunTimeTicks"));
    let child_count = item
        .get("RecursiveItemCount")
        .or_else(|| item.get("ChildCount"))
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok());
    let poster_url = if has_primary_image(item) {
        Some(format!("/_app/jellyfin/{source_id}/image/{id}"))
    } else {
        None
    };
    let stream_url = if kind == "movie" {
        Some(format!("/_app/jellyfin/{source_id}/stream/{id}"))
    } else {
        None
    };

    Some(JellyfinItemDto {
        id: id.to_string(),
        name,
        kind,
        year,
        overview,
        duration_secs,
        child_count,
        poster_url,
        stream_url,
    })
}

fn parse_jellyfin_episode(source_id: &str, item: &Value) -> Option<JellyfinEpisodeDto> {
    let id = item.get("Id")?.as_str()?.trim();
    if id.is_empty() || validate_jellyfin_id(id, "episode").is_err() {
        return None;
    }
    let name = item
        .get("Name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Episode")
        .to_string();
    let season_number = item
        .get("ParentIndexNumber")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok());
    let episode_number = item
        .get("IndexNumber")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok());
    let overview = item
        .get("Overview")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let duration_secs = ticks_to_secs(item.get("RunTimeTicks"));

    Some(JellyfinEpisodeDto {
        id: id.to_string(),
        name,
        season_number,
        episode_number,
        overview,
        duration_secs,
        stream_url: format!("/_app/jellyfin/{source_id}/stream/{id}"),
    })
}

fn is_disallowed_stream_html_content_type(ct: &str) -> bool {
    let essence = ct
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    matches!(
        essence.as_str(),
        "text/html" | "application/xhtml+xml" | "image/svg+xml"
    )
}

impl JellyfinClient {
    async fn read_json_response(
        resp: reqwest::Response,
        context: &str,
    ) -> Result<Value, JellyfinError> {
        let body = match read_response_text_limited(resp, MAX_METADATA_BYTES).await {
            Ok(text) => text,
            Err(ReadLimitError::TooLarge(limit)) => {
                return Err(JellyfinError::TooLarge(format!(
                    "Jellyfin {context} exceeded {limit} byte metadata limit"
                )));
            }
            Err(ReadLimitError::Read(err)) => {
                return Err(JellyfinError::Upstream(format!(
                    "Failed reading Jellyfin {context}: {err}"
                )));
            }
        };
        serde_json::from_str::<Value>(&body).map_err(|err| {
            JellyfinError::Upstream(format!("Invalid Jellyfin {context} JSON: {err}"))
        })
    }

    async fn login_with_credentials(
        &self,
        raw_url: &str,
        username: &str,
        password: &str,
        allow_insecure_tls: bool,
        timeout: std::time::Duration,
    ) -> Result<(String, Option<String>), JellyfinError> {
        let trimmed_user = username.trim();
        let trimmed_pass = password.trim();
        if trimmed_user.is_empty() && trimmed_pass.is_empty() {
            return Err(JellyfinError::BadRequest(
                "Jellyfin requires username/password or an API key".to_string(),
            ));
        }

        // API-key-only mode when username is omitted and password holds the Jellyfin API key.
        if trimmed_user.is_empty() {
            let me_url = build_jellyfin_url(raw_url, "Users/Me", &[])?;
            let mut resolved_user_id: Option<String> = None;
            if let Ok(resp) = self
                .client_for(allow_insecure_tls)
                .get(&me_url)
                .header("X-Emby-Authorization", JELLYFIN_AUTH_HEADER_VALUE)
                .header("X-Emby-Token", trimmed_pass)
                .timeout(timeout)
                .send()
                .await
                && resp.status().is_success()
                && let Ok(json) = Self::read_json_response(resp, "user info").await
            {
                resolved_user_id = json
                    .get("Id")
                    .and_then(Value::as_str)
                    .filter(|id| validate_jellyfin_id(id, "user").is_ok())
                    .map(str::to_string);
            }
            return Ok((trimmed_pass.to_string(), resolved_user_id));
        }

        let auth_url = build_jellyfin_url(raw_url, "Users/AuthenticateByName", &[])?;
        let resp = self
            .client_for(allow_insecure_tls)
            .post(&auth_url)
            .header("X-Emby-Authorization", JELLYFIN_AUTH_HEADER_VALUE)
            .json(&json!({
                "Username": trimmed_user,
                "Pw": password,
            }))
            .timeout(timeout)
            .send()
            .await
            .map_err(|err| {
                JellyfinError::Upstream(format!(
                    "Jellyfin authentication request failed: {}",
                    err.without_url()
                ))
            })?;

        if !resp.status().is_success() {
            return Err(JellyfinError::Upstream(format!(
                "Jellyfin authentication failed (HTTP {})",
                resp.status().as_u16()
            )));
        }

        let json = Self::read_json_response(resp, "authentication").await?;
        let token = json
            .get("AccessToken")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                JellyfinError::Upstream(
                    "Jellyfin authentication response missing AccessToken".to_string(),
                )
            })?
            .to_string();
        let user_id = json
            .get("User")
            .and_then(|u| u.get("Id"))
            .and_then(Value::as_str)
            .filter(|id| validate_jellyfin_id(id, "user").is_ok())
            .map(str::to_string);

        Ok((token, user_id))
    }

    async fn resolve_session(
        &self,
        source: &RemoteSource,
        force_refresh: bool,
    ) -> Result<CachedJellyfinSession, JellyfinError> {
        let fp = compute_source_fingerprint(&source.url, &source.username, &source.password);
        if !force_refresh {
            let guard = self.sessions.read().await;
            if let Some(cached) = guard.get(&source.id)
                && cached.fingerprint == fp
            {
                return Ok(cached.clone());
            }
        }

        let (token, user_id) = self
            .login_with_credentials(
                &source.url,
                &source.username,
                &source.password,
                source.allow_insecure_tls,
                REQUEST_TIMEOUT,
            )
            .await?;

        let session = CachedJellyfinSession {
            fingerprint: fp,
            token,
            user_id,
        };
        let mut guard = self.sessions.write().await;
        guard.insert(source.id.clone(), session.clone());
        Ok(session)
    }

    async fn get_authenticated_json(
        &self,
        source: &RemoteSource,
        build_path: impl Fn(Option<&str>) -> String,
        query_pairs: &[(&str, String)],
        context: &str,
    ) -> Result<Value, JellyfinError> {
        let mut session = self.resolve_session(source, false).await?;
        for attempt in 0..2 {
            let path = build_path(session.user_id.as_deref());
            let mut merged_query = query_pairs.to_vec();
            if let Some(ref uid) = session.user_id
                && !merged_query
                    .iter()
                    .any(|(k, _)| k.eq_ignore_ascii_case("UserId"))
                && !path.to_ascii_lowercase().starts_with("users/")
            {
                merged_query.push(("UserId", uid.clone()));
            }
            let url = build_jellyfin_url(&source.url, &path, &merged_query)?;
            let resp = self
                .client_for(source.allow_insecure_tls)
                .get(&url)
                .header("X-Emby-Authorization", JELLYFIN_AUTH_HEADER_VALUE)
                .header("X-Emby-Token", &session.token)
                .timeout(REQUEST_TIMEOUT)
                .send()
                .await
                .map_err(|err| {
                    JellyfinError::Upstream(format!(
                        "Jellyfin {context} request failed: {}",
                        err.without_url()
                    ))
                })?;

            if resp.status() == reqwest::StatusCode::UNAUTHORIZED && attempt == 0 {
                session = self.resolve_session(source, true).await?;
                continue;
            }
            if !resp.status().is_success() {
                return Err(JellyfinError::Upstream(format!(
                    "Jellyfin {context} returned HTTP {}",
                    resp.status().as_u16()
                )));
            }
            return Self::read_json_response(resp, context).await;
        }

        Err(JellyfinError::Upstream(format!(
            "Jellyfin {context} unauthorized after token refresh"
        )))
    }

    pub async fn test_jellyfin(
        &self,
        raw_url: &str,
        username: &str,
        password: &str,
        allow_insecure_tls: bool,
    ) -> JellyfinTestResult {
        let info_url = match build_jellyfin_url(raw_url, "System/Info/Public", &[]) {
            Ok(u) => u,
            Err(err) => {
                return JellyfinTestResult {
                    ok: false,
                    latency_ms: 0,
                    server_name: None,
                    server_version: None,
                    error: Some(err.to_string()),
                };
            }
        };

        let started = Instant::now();
        let resp = match self
            .client_for(allow_insecure_tls)
            .get(&info_url)
            .header("X-Emby-Authorization", JELLYFIN_AUTH_HEADER_VALUE)
            .timeout(TEST_TIMEOUT)
            .send()
            .await
        {
            Ok(r) => r,
            Err(err) => {
                return JellyfinTestResult {
                    ok: false,
                    latency_ms: started.elapsed().as_millis() as u64,
                    server_name: None,
                    server_version: None,
                    error: Some(format!("Connection failed: {}", err.without_url())),
                };
            }
        };

        if !resp.status().is_success() {
            return JellyfinTestResult {
                ok: false,
                latency_ms: started.elapsed().as_millis() as u64,
                server_name: None,
                server_version: None,
                error: Some(format!(
                    "Jellyfin server returned HTTP {}",
                    resp.status().as_u16()
                )),
            };
        }

        let public_info = match Self::read_json_response(resp, "system info").await {
            Ok(v) => v,
            Err(err) => {
                return JellyfinTestResult {
                    ok: false,
                    latency_ms: started.elapsed().as_millis() as u64,
                    server_name: None,
                    server_version: None,
                    error: Some(err.to_string()),
                };
            }
        };

        let server_name = public_info
            .get("ServerName")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let server_version = public_info
            .get("Version")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        // Verify credentials when username or API key is supplied.
        if !username.trim().is_empty() || !password.trim().is_empty() {
            match self
                .login_with_credentials(
                    raw_url,
                    username,
                    password,
                    allow_insecure_tls,
                    TEST_TIMEOUT,
                )
                .await
            {
                Ok((token, _)) => {
                    if username.trim().is_empty() {
                        if let Ok(sys_url) = build_jellyfin_url(raw_url, "System/Info", &[]) {
                            match self
                                .client_for(allow_insecure_tls)
                                .get(&sys_url)
                                .header("X-Emby-Authorization", JELLYFIN_AUTH_HEADER_VALUE)
                                .header("X-Emby-Token", &token)
                                .timeout(TEST_TIMEOUT)
                                .send()
                                .await
                            {
                                Ok(r) if !r.status().is_success() => {
                                    return JellyfinTestResult {
                                        ok: false,
                                        latency_ms: started.elapsed().as_millis() as u64,
                                        server_name,
                                        server_version,
                                        error: Some(format!(
                                            "Jellyfin API key rejected (HTTP {})",
                                            r.status().as_u16()
                                        )),
                                    };
                                }
                                Err(err) => {
                                    return JellyfinTestResult {
                                        ok: false,
                                        latency_ms: started.elapsed().as_millis() as u64,
                                        server_name,
                                        server_version,
                                        error: Some(format!(
                                            "Jellyfin API key verification failed: {}",
                                            err.without_url()
                                        )),
                                    };
                                }
                                _ => {}
                            }
                        }
                    }
                }
                Err(err) => {
                    return JellyfinTestResult {
                        ok: false,
                        latency_ms: started.elapsed().as_millis() as u64,
                        server_name,
                        server_version,
                        error: Some(err.to_string()),
                    };
                }
            }
        }

        JellyfinTestResult {
            ok: true,
            latency_ms: started.elapsed().as_millis() as u64,
            server_name,
            server_version,
            error: None,
        }
    }

    pub async fn list_items(
        &self,
        source: &RemoteSource,
        kind_filter: Option<&str>,
        search: Option<&str>,
        limit: u32,
        offset: u32,
    ) -> Result<JellyfinItemsResponseDto, JellyfinError> {
        let include_types = match kind_filter
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("movie") => "Movie",
            Some("series") | Some("show") => "Series",
            _ => "Movie,Series",
        };
        let clamped_limit = limit.clamp(1, 100);
        let mut params = vec![
            ("Recursive", "true".to_string()),
            ("IncludeItemTypes", include_types.to_string()),
            (
                "Fields",
                "Overview,ChildCount,RecursiveItemCount,ProductionYear".to_string(),
            ),
            ("SortBy", "DateCreated,SortName".to_string()),
            ("SortOrder", "Descending".to_string()),
            ("Limit", clamped_limit.to_string()),
            ("StartIndex", offset.to_string()),
        ];
        if let Some(q) = search.map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("SearchTerm", q.to_string()));
        }

        let json = self
            .get_authenticated_json(
                source,
                |uid| match uid {
                    Some(u) => format!("Users/{u}/Items"),
                    None => "Items".to_string(),
                },
                &params,
                "catalog items",
            )
            .await?;

        let items = json
            .get("Items")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|entry| parse_jellyfin_item(&source.id, entry))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let total = json
            .get("TotalRecordCount")
            .and_then(Value::as_u64)
            .unwrap_or(items.len() as u64);

        Ok(JellyfinItemsResponseDto { total, items })
    }

    pub async fn get_show(
        &self,
        source: &RemoteSource,
        raw_show_id: &str,
    ) -> Result<JellyfinShowDetailDto, JellyfinError> {
        let show_id = validate_jellyfin_id(raw_show_id, "show")?;

        let show_json = self
            .get_authenticated_json(
                source,
                |uid| match uid {
                    Some(u) => format!("Users/{u}/Items/{show_id}"),
                    None => format!("Items/{show_id}"),
                },
                &[],
                "show detail",
            )
            .await?;

        let show = parse_jellyfin_item(&source.id, &show_json).ok_or_else(|| {
            JellyfinError::Upstream("Jellyfin show detail missing valid item ID".to_string())
        })?;

        let eps_json = self
            .get_authenticated_json(
                source,
                |_| format!("Shows/{show_id}/Episodes"),
                &[("Fields", "Overview".to_string())],
                "show episodes",
            )
            .await?;

        let mut episodes = eps_json
            .get("Items")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|entry| parse_jellyfin_episode(&source.id, entry))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        episodes.sort_by_key(|ep| {
            (
                ep.season_number.unwrap_or(1),
                ep.episode_number.unwrap_or(0),
            )
        });

        Ok(JellyfinShowDetailDto { show, episodes })
    }

    pub async fn proxy_image(
        &self,
        source: &RemoteSource,
        raw_item_id: &str,
    ) -> Result<Response, JellyfinError> {
        let item_id = validate_jellyfin_id(raw_item_id, "item")?;
        let mut session = self.resolve_session(source, false).await?;

        for attempt in 0..2 {
            let url = build_jellyfin_url(
                &source.url,
                &format!("Items/{item_id}/Images/Primary"),
                &[("maxWidth", "480".to_string())],
            )?;
            let resp = self
                .client_for(source.allow_insecure_tls)
                .get(&url)
                .header("X-Emby-Authorization", JELLYFIN_AUTH_HEADER_VALUE)
                .header("X-Emby-Token", &session.token)
                .timeout(REQUEST_TIMEOUT)
                .send()
                .await
                .map_err(|err| {
                    JellyfinError::Upstream(format!(
                        "Jellyfin image request failed: {}",
                        err.without_url()
                    ))
                })?;

            if resp.status() == reqwest::StatusCode::UNAUTHORIZED && attempt == 0 {
                session = self.resolve_session(source, true).await?;
                continue;
            }
            if resp.status() == reqwest::StatusCode::NOT_FOUND {
                return Err(JellyfinError::BadRequest(
                    "Jellyfin item has no primary image".to_string(),
                ));
            }
            if !resp.status().is_success() {
                return Err(JellyfinError::Upstream(format!(
                    "Jellyfin image endpoint returned HTTP {}",
                    resp.status().as_u16()
                )));
            }

            let content_type = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .trim()
                .to_string();
            if is_disallowed_non_raster_header(&content_type)
                || (!content_type.is_empty()
                    && !content_type
                        .to_ascii_lowercase()
                        .starts_with("application/octet-stream")
                    && !content_type.to_ascii_lowercase().starts_with("image/jpg")
                    && !is_safe_raster_image_content_type(&content_type))
            {
                return Err(JellyfinError::Unsupported(format!(
                    "Jellyfin image endpoint returned disallowed Content-Type '{content_type}'"
                )));
            }

            return build_sniffed_raster_image_response(resp, MAX_IMAGE_BYTES, "Jellyfin poster")
                .await
                .map_err(|err| match err {
                    SniffImageError::TooLarge(m) => JellyfinError::TooLarge(m),
                    SniffImageError::Unsupported(m) => JellyfinError::Unsupported(m),
                    SniffImageError::Upstream(m) => JellyfinError::Upstream(m),
                });
        }

        Err(JellyfinError::Upstream(
            "Jellyfin image unauthorized after token refresh".to_string(),
        ))
    }

    pub async fn proxy_stream(
        &self,
        source: &RemoteSource,
        raw_item_id: &str,
        req_headers: &HeaderMap,
        is_head: bool,
    ) -> Result<Response, JellyfinError> {
        let item_id = validate_jellyfin_id(raw_item_id, "item")?;
        let mut session = self.resolve_session(source, false).await?;

        for attempt in 0..2 {
            let url = build_jellyfin_url(
                &source.url,
                &format!("Videos/{item_id}/stream"),
                &[("static", "true".to_string())],
            )?;
            let client = self.client_for(source.allow_insecure_tls);
            let mut req = if is_head {
                client.head(&url)
            } else {
                client.get(&url)
            };
            req = req
                .header("X-Emby-Authorization", JELLYFIN_AUTH_HEADER_VALUE)
                .header("X-Emby-Token", &session.token);

            if let Some(range) = req_headers.get(RANGE)
                && let Ok(val) = reqwest::header::HeaderValue::from_bytes(range.as_bytes())
            {
                req = req.header(reqwest::header::RANGE, val);
            }
            if let Some(if_range) = req_headers.get(IF_RANGE)
                && let Ok(val) = reqwest::header::HeaderValue::from_bytes(if_range.as_bytes())
            {
                req = req.header(reqwest::header::IF_RANGE, val);
            }

            let upstream = req.send().await.map_err(|err| {
                JellyfinError::Upstream(format!(
                    "Jellyfin stream request failed: {}",
                    err.without_url()
                ))
            })?;

            if upstream.status() == reqwest::StatusCode::UNAUTHORIZED && attempt == 0 {
                session = self.resolve_session(source, true).await?;
                continue;
            }

            let status =
                StatusCode::from_u16(upstream.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
            if !status.is_success() && status != StatusCode::RANGE_NOT_SATISFIABLE {
                return Err(JellyfinError::Upstream(format!(
                    "Jellyfin stream endpoint returned HTTP {}",
                    status.as_u16()
                )));
            }

            let content_type = upstream
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .trim()
                .to_string();
            if is_disallowed_stream_html_content_type(&content_type) {
                return Err(JellyfinError::Unsupported(format!(
                    "Jellyfin stream endpoint returned disallowed Content-Type '{content_type}'"
                )));
            }

            let mut out_headers = HeaderMap::new();
            for hdr in [
                CONTENT_TYPE,
                CONTENT_LENGTH,
                CONTENT_RANGE,
                ACCEPT_RANGES,
                ETAG,
                LAST_MODIFIED,
                CONTENT_DISPOSITION,
            ] {
                if let Some(val) = upstream.headers().get(hdr.as_str())
                    && let Ok(axum_val) = HeaderValue::from_bytes(val.as_bytes())
                {
                    out_headers.insert(hdr, axum_val);
                }
            }
            if !out_headers.contains_key(ACCEPT_RANGES)
                && (status == StatusCode::PARTIAL_CONTENT
                    || out_headers.contains_key(CONTENT_RANGE))
            {
                out_headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
            }
            apply_proxy_security_headers(&mut out_headers);

            let body = if is_head {
                Body::empty()
            } else {
                Body::from_stream(upstream.bytes_stream())
            };
            let mut response = Response::new(body);
            *response.status_mut() = status;
            *response.headers_mut() = out_headers;
            return Ok(response);
        }

        Err(JellyfinError::Upstream(
            "Jellyfin stream unauthorized after token refresh".to_string(),
        ))
    }
}
