use reqwest::header::{ACCEPT, USER_AGENT};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::MediaKind;

use super::dto::SourceSummaryDto;
use crate::http::{
    DEFAULT_WEBVIEW_UA, HttpClientConfig, get_or_build_async_client, resolve_relative_url,
    validate_target_url_async,
};

const MAX_REPO_INDEX_BYTES: usize = 4 * 1024 * 1024;
const MAX_REPO_PLUGIN_JS_BYTES: usize = 2 * 1024 * 1024;
const MAX_INSTALL_BATCH_ITEMS: usize = 50;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginRepoListResponseDto {
    pub repos: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct UpdatePluginReposRequest {
    pub repos: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct FetchRepoCatalogRequest {
    pub repo_url: Option<String>,
    pub domain: Option<MediaKind>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ResolvePluginUrlRequest {
    pub url: String,
    pub domain: Option<MediaKind>,
    pub source_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
struct RawRepoIndexEnvelope {
    #[serde(default)]
    name: Option<String>,
    #[serde(default, alias = "repoUrl")]
    repo_url: Option<String>,
    #[serde(default)]
    plugins: Vec<RawRepoPluginEntry>,
}

#[derive(Debug, Clone, Deserialize)]
struct RawRepoPluginEntry {
    id: String,
    name: String,
    #[serde(default = "default_version")]
    version: String,
    domain: MediaKind,
    #[serde(alias = "baseUrl")]
    base_url: String,
    #[serde(default)]
    group: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    path: String,
    #[serde(default, alias = "downloadUrl", alias = "url")]
    download_url: Option<String>,
    #[serde(default)]
    sha256: Option<String>,
}

fn default_version() -> String {
    "1.0.0".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoCatalogSummaryDto {
    pub repo_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub plugin_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoFetchErrorDto {
    pub repo_url: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoPluginEntryDto {
    pub id: String,
    pub name: String,
    pub version: String,
    pub domain: MediaKind,
    pub base_url: String,
    #[serde(default)]
    pub group: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub path: String,
    pub download_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    pub repo_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed_source_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed_version: Option<String>,
    pub has_update: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoCatalogResponseDto {
    pub repos: Vec<RepoCatalogSummaryDto>,
    pub plugins: Vec<RepoPluginEntryDto>,
    pub errors: Vec<RepoFetchErrorDto>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct InstallRepoPluginItem {
    pub download_url: String,
    #[serde(default)]
    pub expected_sha256: Option<String>,
    #[serde(default)]
    pub domain: Option<MediaKind>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct InstallRepoPluginsRequest {
    pub items: Vec<InstallRepoPluginItem>,
}

/// Compares dotted numeric / SemVer strings (including pre-release ordering like `1.0.0 > 1.0.0-beta.1`).
pub fn is_newer_version(remote: &str, installed: &str) -> bool {
    let clean_r = remote.trim().trim_start_matches(['v', 'V']);
    let clean_i = installed.trim().trim_start_matches(['v', 'V']);
    if clean_r.is_empty() || clean_r == clean_i {
        return false;
    }

    let (r_nums, r_pre, r_ok) = parse_semver_parts(clean_r);
    let (i_nums, i_pre, i_ok) = parse_semver_parts(clean_i);
    if r_ok && i_ok {
        let max_len = r_nums.len().max(i_nums.len());
        for idx in 0..max_len {
            let rv = r_nums.get(idx).copied().unwrap_or(0);
            let iv = i_nums.get(idx).copied().unwrap_or(0);
            if rv != iv {
                return rv > iv;
            }
        }
        return match (r_pre, i_pre) {
            (None, Some(_)) => true,
            (Some(_), None) => false,
            (None, None) => false,
            (Some(rp), Some(ip)) => compare_prerelease(rp, ip) == std::cmp::Ordering::Greater,
        };
    }

    clean_r != clean_i
}

fn parse_semver_parts(s: &str) -> (Vec<u64>, Option<&str>, bool) {
    let without_build = s.split('+').next().unwrap_or(s);
    let (core, prerelease) = match without_build.split_once('-') {
        Some((c, pre)) => (c, (!pre.trim().is_empty()).then_some(pre.trim())),
        None => (without_build, None),
    };
    let mut nums = Vec::new();
    for seg in core.split('.') {
        if let Ok(n) = seg.trim().parse::<u64>() {
            nums.push(n);
        } else {
            return (Vec::new(), None, false);
        }
    }
    if !nums.is_empty() {
        (nums, prerelease, true)
    } else {
        (Vec::new(), None, false)
    }
}

fn compare_prerelease(a: &str, b: &str) -> std::cmp::Ordering {
    let a_parts: Vec<&str> = a.split('.').collect();
    let b_parts: Vec<&str> = b.split('.').collect();
    for (ap, bp) in a_parts.iter().zip(b_parts.iter()) {
        let ord = match (ap.parse::<u64>(), bp.parse::<u64>()) {
            (Ok(an), Ok(bn)) => an.cmp(&bn),
            (Ok(_), Err(_)) => std::cmp::Ordering::Less,
            (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
            (Err(_), Err(_)) => ap.cmp(bp),
        };
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    a_parts.len().cmp(&b_parts.len())
}

async fn read_bounded_bytes(
    mut resp: reqwest::Response,
    max_bytes: usize,
    label: &str,
) -> DomainResult<Vec<u8>> {
    if let Some(len) = resp.content_length()
        && len > max_bytes as u64
    {
        return Err(DomainError::Validation(format!(
            "{label}体积超出上限 ({len} > {max_bytes} bytes)"
        )));
    }
    let mut buf = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| DomainError::Validation(format!("读取{label}失败: {e}")))?
    {
        if buf.len() + chunk.len() > max_bytes {
            return Err(DomainError::Validation(format!(
                "{label}体积超出上限 ({max_bytes} bytes)"
            )));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

fn resolve_entry_download_url(
    index_url: &str,
    repo_base_url: Option<&str>,
    entry: &RawRepoPluginEntry,
) -> String {
    if let Some(ref explicit) = entry.download_url {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            return resolve_relative_url(trimmed, index_url);
        }
    }
    let rel = entry.path.trim().trim_start_matches('/');
    if let Some(base) = repo_base_url.map(str::trim).filter(|s| !s.is_empty()) {
        let normalized_base = format!("{}/", base.trim_end_matches('/'));
        return resolve_relative_url(rel, &normalized_base);
    }
    resolve_relative_url(rel, index_url)
}

fn match_installed_plugin<'a>(
    entry: &RawRepoPluginEntry,
    installed: &'a [SourceSummaryDto],
) -> Option<&'a SourceSummaryDto> {
    let norm_url = |u: &str| u.trim().trim_end_matches('/').to_ascii_lowercase();
    let target_base = norm_url(&entry.base_url);
    installed.iter().find(|inst| {
        if inst.domain != entry.domain {
            return false;
        }
        if let Some(ref pid) = inst.plugin_id
            && pid.eq_ignore_ascii_case(entry.id.trim())
        {
            return true;
        }
        norm_url(&inst.source_url) == target_base && inst.name.trim() == entry.name.trim()
    })
}

pub async fn fetch_repo_catalogs(
    repo_urls: &[String],
    domain_filter: Option<MediaKind>,
    installed: &[SourceSummaryDto],
    http_config: &HttpClientConfig,
) -> DomainResult<RepoCatalogResponseDto> {
    let client = get_or_build_async_client(
        http_config.timeout_secs.max(10),
        http_config.allow_private_ips,
        http_config.proxy_url.as_deref(),
    )
    .map_err(DomainError::Storage)?;

    let mut repos_summary = Vec::new();
    let mut plugins_out = Vec::new();
    let mut errors_out = Vec::new();

    for raw_repo in repo_urls {
        let trimmed_repo = raw_repo.trim();
        if trimmed_repo.is_empty() {
            continue;
        }
        let validated =
            match validate_target_url_async(trimmed_repo, http_config.allow_private_ips).await {
                Ok(u) => u,
                Err(err) => {
                    errors_out.push(RepoFetchErrorDto {
                        repo_url: trimmed_repo.to_string(),
                        error: err,
                    });
                    continue;
                }
            };

        let send_res = client
            .get(validated.clone())
            .header(USER_AGENT, DEFAULT_WEBVIEW_UA)
            .header(ACCEPT, "application/json, text/plain, */*")
            .send()
            .await;

        let resp = match send_res {
            Ok(r) => r,
            Err(e) => {
                errors_out.push(RepoFetchErrorDto {
                    repo_url: trimmed_repo.to_string(),
                    error: format!("请求订阅源失败: {e}"),
                });
                continue;
            }
        };

        if !resp.status().is_success() {
            errors_out.push(RepoFetchErrorDto {
                repo_url: trimmed_repo.to_string(),
                error: format!("订阅源返回 HTTP {}", resp.status().as_u16()),
            });
            continue;
        }

        let bytes = match read_bounded_bytes(resp, MAX_REPO_INDEX_BYTES, "订阅源索引").await {
            Ok(b) => b,
            Err(e) => {
                errors_out.push(RepoFetchErrorDto {
                    repo_url: trimmed_repo.to_string(),
                    error: e.to_string(),
                });
                continue;
            }
        };

        let parsed_envelope: Result<RawRepoIndexEnvelope, _> =
            serde_json::from_slice::<RawRepoIndexEnvelope>(&bytes).or_else(|_| {
                serde_json::from_slice::<Vec<RawRepoPluginEntry>>(&bytes).map(|list| {
                    RawRepoIndexEnvelope {
                        name: None,
                        repo_url: None,
                        plugins: list,
                    }
                })
            });

        let envelope = match parsed_envelope {
            Ok(env) => env,
            Err(e) => {
                errors_out.push(RepoFetchErrorDto {
                    repo_url: trimmed_repo.to_string(),
                    error: format!("解析 index.min.json 失败: {e}"),
                });
                continue;
            }
        };

        let mut count_for_repo = 0usize;
        for entry in envelope.plugins {
            if let Some(df) = domain_filter
                && entry.domain != df
            {
                continue;
            }
            let download_url = resolve_entry_download_url(
                validated.as_str(),
                envelope.repo_url.as_deref(),
                &entry,
            );
            if download_url.trim().is_empty() {
                continue;
            }
            let matched = match_installed_plugin(&entry, installed);
            let installed_ver = matched.and_then(|m| m.version.clone());
            let has_update = installed_ver
                .as_deref()
                .is_some_and(|iv| is_newer_version(&entry.version, iv));

            plugins_out.push(RepoPluginEntryDto {
                id: entry.id.trim().to_string(),
                name: super::helpers::clean_plugin_display_name(&entry.name),
                version: entry.version.trim().to_string(),
                domain: entry.domain,
                base_url: entry.base_url.trim().to_string(),
                group: entry.group.trim().to_string(),
                description: entry
                    .description
                    .map(|d| d.trim().to_string())
                    .filter(|d| !d.is_empty()),
                path: entry.path.trim().to_string(),
                download_url,
                sha256: entry
                    .sha256
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty()),
                repo_url: trimmed_repo.to_string(),
                repo_name: envelope.name.clone(),
                installed_source_id: matched.map(|m| m.id),
                installed_version: installed_ver,
                has_update,
            });
            count_for_repo += 1;
        }

        repos_summary.push(RepoCatalogSummaryDto {
            repo_url: trimmed_repo.to_string(),
            name: envelope.name,
            plugin_count: count_for_repo,
        });
    }

    Ok(RepoCatalogResponseDto {
        repos: repos_summary,
        plugins: plugins_out,
        errors: errors_out,
    })
}

pub async fn download_and_verify_repo_plugins(
    items: &[InstallRepoPluginItem],
    http_config: &HttpClientConfig,
) -> DomainResult<Vec<(Option<MediaKind>, String)>> {
    if items.is_empty() {
        return Err(DomainError::Validation("请至少选择一个要安装的插件".into()));
    }
    if items.len() > MAX_INSTALL_BATCH_ITEMS {
        return Err(DomainError::Validation(format!(
            "单次最多安装 {MAX_INSTALL_BATCH_ITEMS} 个插件"
        )));
    }

    let client = get_or_build_async_client(
        http_config.timeout_secs.max(15),
        http_config.allow_private_ips,
        http_config.proxy_url.as_deref(),
    )
    .map_err(DomainError::Storage)?;

    let mut downloaded = Vec::with_capacity(items.len());
    for item in items {
        let raw_url = item.download_url.trim();
        let validated = validate_target_url_async(raw_url, http_config.allow_private_ips)
            .await
            .map_err(DomainError::Validation)?;

        let resp = client
            .get(validated)
            .header(USER_AGENT, DEFAULT_WEBVIEW_UA)
            .header(ACCEPT, "application/javascript, text/plain, */*")
            .send()
            .await
            .map_err(|e| DomainError::Validation(format!("下载插件 '{raw_url}' 失败: {e}")))?;

        if !resp.status().is_success() {
            return Err(DomainError::Validation(format!(
                "下载插件 '{raw_url}' 返回 HTTP {}",
                resp.status().as_u16()
            )));
        }

        let bytes = read_bounded_bytes(resp, MAX_REPO_PLUGIN_JS_BYTES, "远程插件脚本").await?;
        if let Some(ref expected) = item
            .expected_sha256
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let actual = hex::encode(Sha256::digest(&bytes));
            if !actual.eq_ignore_ascii_case(expected) {
                return Err(DomainError::Validation(format!(
                    "插件 '{raw_url}' SHA-256 校验失败（期望 {expected}，实际 {actual}）"
                )));
            }
        }

        let js_source = String::from_utf8(bytes).map_err(|e| {
            DomainError::Validation(format!("插件 '{raw_url}' 不是有效的 UTF-8 文本: {e}"))
        })?;
        downloaded.push((item.domain, js_source));
    }

    Ok(downloaded)
}
