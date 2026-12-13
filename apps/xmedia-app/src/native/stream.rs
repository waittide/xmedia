//! A short-lived, loopback-only media endpoint for libmpv. It exposes only the
//! selected resource and URLs referenced by playlists, never the general API.
use super::{Player, client::Client};
use anyhow::{Result, ensure};
use axum::{
    Router,
    body::to_bytes,
    extract::Path,
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use uuid::Uuid;

type Resources = Arc<Mutex<HashMap<String, String>>>;
fn register(paths: &mut HashMap<String, String>, resource: String) -> String {
    let ext = if resource.starts_with("/video/online/hls-proxy?") {
        "m3u8"
    } else {
        "media"
    };
    let name = format!("{}.{ext}", Uuid::new_v4());
    paths.insert(name.clone(), resource);
    name
}
fn rewrite(manifest: &str, paths: &mut HashMap<String, String>) -> Result<String> {
    fn child(url: &str, paths: &mut HashMap<String, String>) -> Result<String> {
        let relative = url.strip_prefix("/api/v1").unwrap_or(url);
        ensure!(
            relative.starts_with("/video/online/hls-proxy?")
                || relative.starts_with("/video/online/stream-proxy?")
                || relative.starts_with("/video/online/subtitle-proxy?"),
            "播放列表包含无效的分片地址"
        );
        ensure!(paths.len() < 65536, "播放列表过大");
        Ok(register(paths, relative.to_string()))
    }
    let mut result = String::new();
    for line in manifest.lines() {
        let line = line.trim();
        if let Some((start, rest)) = line.split_once("URI=\"")
            && line.starts_with("#EXT")
        {
            let (url, end) = rest
                .split_once('"')
                .ok_or_else(|| anyhow::anyhow!("不完整的分片地址"))?;
            result += &format!("{start}URI=\"{}\"{end}", child(url, paths)?);
        } else if line.is_empty() || line.starts_with('#') {
            result += line;
        } else {
            result += &child(line, paths)?;
        }
        result.push('\n');
    }
    Ok(result)
}
async fn relay(
    c: Client,
    paths: Resources,
    key: String,
    method: Method,
    headers: HeaderMap,
) -> Result<Response> {
    let path = paths.lock().unwrap().get(&key).cloned();
    let Some(path) = path else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };
    let res = c
        .media_response(path, method.clone(), headers.get(header::RANGE))
        .await?;
    if method == Method::GET
        && res.status().is_success()
        && res
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.to_ascii_lowercase().contains("mpegurl"))
    {
        let bytes = to_bytes(res.into_body(), 8 * 1024 * 1024).await?;
        let text = rewrite(std::str::from_utf8(&bytes)?, &mut paths.lock().unwrap())?;
        return Ok((
            [(header::CONTENT_TYPE, "application/vnd.apple.mpegurl")],
            text,
        )
            .into_response());
    }
    Ok(res)
}
impl Client {
    pub(super) async fn stream(&self, title: String, path: String, video: bool) -> Result<Player> {
        ensure!(
            path.starts_with("/_app/")
                || path.starts_with("/video/")
                || path.starts_with("/music/"),
            "无效的媒体地址"
        );
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
        let paths = Resources::default();
        let key = register(&mut paths.lock().unwrap(), path);
        let url = format!("http://{}/{key}", listener.local_addr()?);
        let client = self.clone();
        let service = Router::new().route(
            "/{key}",
            get(
                move |Path(key): Path<String>, headers: HeaderMap, method: Method| {
                    let result = relay(client.clone(), paths.clone(), key, method, headers);
                    async move {
                        result
                            .await
                            .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
                    }
                },
            ),
        );
        let (stop, mut stopped) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            tokio::select! {_=axum::serve(listener,service).into_future()=>(),_=&mut stopped=>()}
        });
        let mut player = Player::open(title, &url, video).map_err(anyhow::Error::msg)?;
        player.stream_guard = Some(stop);
        Ok(player)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn playlists_keep_nested_requests_on_relay() {
        let mut resources = HashMap::new();
        let text=rewrite("#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"/api/v1/video/online/stream-proxy?url=abc\"\n/api/v1/video/online/hls-proxy?url=def\n",&mut resources).unwrap();
        assert_eq!(resources.len(), 2);
        assert!(!text.contains("/api/v1"));
        assert!(text.ends_with(".m3u8\n"));
        assert!(rewrite("#EXTM3U\nnot-a-media-path", &mut resources).is_err());
    }
}
