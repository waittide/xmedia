use crate::{
    app_config::AppConfigStore, gateway::detect_media_kind, local_engine::LocalEngine, mpv::Player,
};
use anyhow::{Context, Result, bail, ensure};
use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    http::{Method, Request},
};
use cpui::Bitmap;
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::Duration,
};
use tower::ServiceExt;
use uuid::Uuid;
use xmedia::local_media_export::LocalMediaTarget;
use xmedia_core::infra::media_root::ManagedMediaRoot;

pub use xmedia_core::domain::library::MediaKind as Kind;
pub const KINDS: [Kind; 4] = [Kind::Book, Kind::Comic, Kind::Music, Kind::Video];
const MAX_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone)]
pub struct Item {
    pub cover: Option<Arc<Cover>>,
    pub kind: Kind,
    pub id: Uuid,
    pub title: String,
    pub detail: String,
    pub format: String,
    pub created: String,
    pub favorite: bool,
    pub online: bool,
    pub tracking: Option<Box<Value>>,
    pub offline: Option<Offline>,
    pub scroll: f32,
    pub fraction: Option<f32>,
    pub position: u64,
    pub group: String,
    pub history: String,
    pub last_active: Option<std::time::Instant>,
    pub resume: Option<(Option<Uuid>, u64)>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Offline {
    pub bytes: u64,
    pub cached: u64,
    pub total: u64,
}
impl Offline {
    pub(super) fn from_row(kind: Kind, row: &Value) -> Option<Self> {
        let info = &row["online_tracking"];
        if !info.is_object() {
            return None;
        }
        let bytes = row["file_size"].as_u64().unwrap_or_default();
        match kind {
            Kind::Book => Some(Self {
                bytes,
                cached: info["cached_chapters"].as_u64().unwrap_or(0),
                total: info["total_chapters"].as_u64().unwrap_or(0),
            }),
            Kind::Comic => Some(Self {
                total: row["chapter_count"].as_u64().unwrap_or(0),
                ..Default::default()
            }),
            _ => Some(Self {
                bytes,
                cached: u64::from(info["cached"] == true),
                total: 1,
            }),
        }
    }
}
pub struct Cover {
    pub path: String,
    pub requested: OnceLock<()>,
    pub bitmap: OnceLock<Option<Bitmap>>,
}

impl Item {
    // Keep the newest local interaction ahead of catalog timestamps until refresh.
    pub(super) fn record_use(&mut self) {
        self.last_active = Some(std::time::Instant::now());
    }
    pub(super) fn parse(kind: Kind, v: &Value) -> Result<Self> {
        let field = |name: &str| v[name].as_str().unwrap_or_default().to_owned();
        let meta = if kind == Kind::Book {
            &v["metadata"]
        } else {
            v
        };
        let format = field("format").to_lowercase();
        let detail = match kind {
            Kind::Book => meta["authors"][0]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| format.to_uppercase()),
            Kind::Comic => format!("{} 话", v["chapter_count"].as_u64().unwrap_or_default()),
            Kind::Music => field("artist_name"),
            Kind::Video => v["year"]
                .as_u64()
                .map(|y| y.to_string())
                .unwrap_or_else(|| field("show_title")),
        };
        let id = field("id").parse()?;
        let path = match kind {
            Kind::Book if v["has_cover"] == true => Some(format!("/book/books/{id}/cover")),
            Kind::Comic => v["cover_url"]
                .as_str()
                .and_then(|s| s.strip_prefix("/api/v1/comic/covers/"))
                .map(|k| format!("/comic/covers/{k}")),
            Kind::Music => v["cover_key"]
                .as_str()
                .map(|k| format!("/music/covers/{k}?size=360")),
            Kind::Video => v["poster_key"]
                .as_str()
                .map(|k| format!("/video/posters/{k}?size=360")),
            _ => None,
        };
        let cover = path.map(|path| {
            Arc::new(Cover {
                path,
                requested: OnceLock::new(),
                bitmap: OnceLock::new(),
            })
        });
        Ok(Item {
            cover,
            kind,
            id,
            title: meta["title"].as_str().unwrap_or("未命名").to_owned(),
            detail,
            format,
            created: field("created_at"),
            fraction: match kind {
                Kind::Book => v["progress"]["progress_percent"].as_f64().map(|n| n / 100.),
                Kind::Video => v["progress"]["position_secs"]
                    .as_f64()
                    .zip(v["progress"]["duration_secs"].as_f64())
                    .filter(|(_, d)| *d > 0.)
                    .map(|(n, d)| n / d),
                Kind::Comic => v["continue_reading"]["current_page"]
                    .as_f64()
                    .zip(v["continue_reading"]["total_pages"].as_f64())
                    .filter(|(_, d)| *d > 0.)
                    .map(|(n, d)| n / d),
                Kind::Music => None,
            }
            .map(|v| v.clamp(0., 1.) as f32),
            scroll: v["progress"]["scroll_ratio"]
                .as_f64()
                .unwrap_or_default()
                .clamp(0., 1.) as f32,
            position: if v["progress"]["completed"] == true {
                0
            } else {
                v["progress"]["position_secs"].as_f64().unwrap_or_default() as u64
            },
            group: match kind {
                Kind::Music => field("album_title"),
                Kind::Video => field("show_title"),
                Kind::Book => field("series"),
                Kind::Comic => String::new(),
            },
            last_active: None,
            history: match kind {
                Kind::Music => field("last_played_at"),
                Kind::Video => v["progress"]["updated_at"]
                    .as_str()
                    .unwrap_or_default()
                    .into(),
                Kind::Book => field("last_read_at"),
                Kind::Comic => v["continue_reading"]["last_read_at"]
                    .as_str()
                    .unwrap_or_default()
                    .into(),
            },
            offline: Offline::from_row(kind, v),
            tracking: v["online_tracking"]
                .is_object()
                .then(|| Box::new(v["online_tracking"].clone())),
            online: v["online_tracking"].is_object() && v["online_tracking"]["cached"] != true,
            favorite: v["is_favorite"].as_bool().unwrap_or_default() || !v["starred_at"].is_null(),
            resume: match kind {
                Kind::Book => v["progress"]["chapter_index"].as_u64().map(|i| (None, i)),
                Kind::Comic => v["continue_reading"]["chapter_id"]
                    .as_str()
                    .and_then(|id| id.parse().ok())
                    .map(|id| {
                        (
                            Some(id),
                            v["continue_reading"]["current_page"].as_u64().unwrap_or(1),
                        )
                    }),
                _ => None,
            },
        })
    }
}

#[derive(Clone)]
pub enum Section {
    Tracked(u64),
    Pdf(Arc<Bytes>, usize),
    Text(u64),
    Html(String),
    Pages(Uuid, u64),
}
#[derive(Clone)]
pub struct Chapter {
    pub title: String,
    pub section: Section,
}
pub enum Page {
    Document(Vec<super::document::Block>),
    Text(String),
    Image(Bitmap),
    Spread(Bitmap, Bitmap),
}

#[derive(Clone)]
struct Remote {
    account: String,
    http: reqwest::Client,
    base: String,
    token: String,
}
#[derive(Clone)]
pub struct Client {
    engine: LocalEngine,
    #[cfg(target_os = "android")]
    pub(super) config: AppConfigStore,
    router: Router,
    remote: Option<Remote>,
    _sync_shutdown: tokio::sync::watch::Sender<bool>,
    sync: Arc<crate::sync_client::SyncClientManager>,
}

impl Client {
    pub async fn open(data: PathBuf) -> Result<Self> {
        let config = AppConfigStore::open(data.join("app_config.json"));
        let root =
            ManagedMediaRoot::with_custom_root(&data, config.snapshot().normalized_storage_dir());
        let (engine, router) = LocalEngine::start_with_media_root(data.clone(), None, root).await?;
        let repos = crate::repositories::RepositoryStore::open_shared_with_key(
            data.join("repositories.json"),
            engine.secret_encryption_key(),
        )?;
        let icons = crate::app_icon::AppIconStore::open(data.join("app_icon.txt"), None);
        // This router is only dispatched via tower::ServiceExt::oneshot. It has no listener.
        let state = crate::gateway::StandaloneGatewayState::new_with_app_config(
            engine.clone(),
            repos,
            icons,
            config.clone(),
            crate::mobile_ui::MobileUiBridge::new(),
            80,
            None,
        )?;
        let sync = state.sync_client.clone();
        let (shutdown, rx) = tokio::sync::watch::channel(false);
        sync.spawn_background_loop(rx);
        let router = crate::gateway::build_gateway_router(state, router);
        Ok(Self {
            engine,
            #[cfg(target_os = "android")]
            config,
            router,
            remote: None,
            _sync_shutdown: shutdown,
            sync,
        })
    }
    #[cfg(target_os = "android")]
    pub(super) fn connect_tree(
        &self,
        app: cpui::AndroidApp,
        notices: std::sync::mpsc::Sender<String>,
        wake: cpui::Waker,
    ) {
        let config = self.config.clone();
        let data = self.engine.data_dir.clone();
        self.engine
            .media_root
            .set_file_notifier(Some(Arc::new(move |path| {
                let cfg = config.snapshot();
                let Some(tree) = cfg.storage_tree.as_deref() else {
                    return;
                };
                let root = ManagedMediaRoot::with_custom_root(&data, cfg.normalized_storage_dir());
                let relative = KINDS.into_iter().find_map(|kind| {
                    path.strip_prefix(root.uploads_dir(kind)).ok().map(|part| {
                        PathBuf::from(ManagedMediaRoot::domain_folder_name(kind)).join(part)
                    })
                });
                let saved = relative
                    .context("媒体目录已更改，未写入所选文件夹")
                    .and_then(|key| super::picker::write_media(&app, tree, path, &key));
                if let Err(e) = saved {
                    let _ = notices.send(e.to_string());
                    wake.wake();
                }
            })));
    }
    pub async fn login(
        &mut self,
        address: String,
        username: String,
        password: String,
    ) -> Result<()> {
        let url = url::Url::parse(address.trim())?;
        ensure!(
            matches!(url.scheme(), "https" | "http")
                && url.has_host()
                && url.query().is_none()
                && url.fragment().is_none()
                && url.username().is_empty()
                && url.password().is_none(),
            "请输入完整的服务器地址"
        );
        let base = format!("{}/api/v1", url.as_str().trim_end_matches('/'));
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(60))
            .build()?;
        let v: Value = http
            .post(format!("{base}/auth/login"))
            .json(&json!({"username":username,"password":password}))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let token = v["token"].as_str().context("服务器未返回会话")?.to_owned();
        if self
            .remote
            .as_ref()
            .is_some_and(|r| r.base != base || r.token != token)
        {
            self.local().await;
        }
        self.remote = Some(Remote {
            http,
            base,
            token,
            account: username,
        });
        Ok(())
    }
    pub async fn local(&mut self) {
        if let Some(remote) = self.remote.take() {
            let _ = remote
                .http
                .post(format!("{}/auth/logout", remote.base))
                .bearer_auth(remote.token)
                .timeout(Duration::from_secs(3))
                .send()
                .await;
        }
    }
    pub(super) fn data_dir(&self) -> &std::path::Path {
        &self.engine.data_dir
    }
    pub fn source(&self) -> String {
        self.remote
            .as_ref()
            .map(|r| format!("{} · {}", r.account, r.base.trim_end_matches("/api/v1")))
            .unwrap_or_else(|| "本机媒体库".to_owned())
    }

    // Dispatch the embedded API in-process. No listening port or browser is needed.
    pub(super) async fn get(&self, path: &str) -> Result<Bytes> {
        self.request(Method::GET, path, None).await
    }
    pub(super) async fn request(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Bytes> {
        let limit = if path.starts_with("/book/books/") && path.ends_with("/file") {
            512 * 1024 * 1024
        } else {
            MAX_BYTES
        };
        let host = path.starts_with("/_app/");
        if !host && let Some(remote) = &self.remote {
            let mut req = remote
                .http
                .request(method, format!("{}{path}", remote.base))
                .bearer_auth(&remote.token);
            if let Some(value) = body {
                req = req.json(&value);
            }
            let mut response = req.send().await?.error_for_status()?;
            ensure!(
                response.status().is_success(),
                "服务器返回 {}",
                response.status()
            );
            let mut buf = Vec::new();
            while let Some(chunk) = response.chunk().await? {
                ensure!(buf.len() + chunk.len() <= limit, "资源过大");
                buf.extend_from_slice(&chunk);
            }
            return Ok(buf.into());
        }
        let session = self.engine.issue_auto_session().await?;
        let req = Request::builder()
            .method(method)
            .uri(if host {
                path.to_owned()
            } else {
                format!("/api/v1{path}")
            })
            .header("host", "127.0.0.1")
            .header(
                crate::gateway::APP_HEADER_NAME,
                crate::gateway::APP_HEADER_VALUE,
            )
            .header("Content-Type", "application/json")
            .header("Authorization", format!("Bearer {}", session.token))
            .body(body.map(|v| Body::from(v.to_string())).unwrap_or_default())?;
        let res = self.router.clone().oneshot(req).await?;
        if !res.status().is_success() {
            let status = res.status();
            let body = to_bytes(res.into_body(), 64 * 1024)
                .await
                .unwrap_or_default();
            let error: Value = serde_json::from_slice(&body).unwrap_or_default();
            bail!(
                "{} · {}",
                status,
                error["message"]
                    .as_str()
                    .or_else(|| error["error"].as_str())
                    .unwrap_or("请求失败")
            );
        }
        Ok(to_bytes(res.into_body(), limit).await?)
    }
    pub async fn favorite(&self, item: &Item) -> Result<()> {
        let id = item.id;
        let favorite = !item.favorite;
        let path = match item.kind {
            Kind::Book => format!("/book/books/{id}/favorite"),
            Kind::Comic => format!("/comic/series/{id}/favorite"),
            Kind::Video => format!("/video/favorites/video/{id}"),
            Kind::Music => {
                let path = if favorite {
                    "/music/starred"
                } else {
                    "/music/unstarred"
                };
                self.request(Method::POST, path, Some(json!({"ids":[id]})))
                    .await?;
                return Ok(());
            }
        };
        self.request(Method::PUT, &path, Some(json!({"favorite":favorite})))
            .await?;
        Ok(())
    }
    pub async fn progress(
        &self,
        id: Uuid,
        section: &Section,
        page: u64,
        index: usize,
        total: usize,
    ) -> Result<()> {
        let (path, body) = match section {
            Section::Pdf(_, i) => (
                format!("/book/books/{id}/progress"),
                json!({"chapter_index":index,"page_number":i+1,"locator":format!("page:{}",i+1),"progress_percent":100.*(index+1) as f64/total.max(1) as f64}),
            ),
            Section::Pages(chapter, _) => (
                format!("/comic/chapters/{chapter}/progress"),
                json!({"current_page":page}),
            ),
            _ => {
                let locator = if let Section::Html(href) = section {
                    href.clone()
                } else {
                    format!("chapter:{index}")
                };
                (
                    format!("/book/books/{id}/progress"),
                    json!({"chapter_index":index,"locator":locator,"progress_percent":100.*index as f64/total.max(1) as f64}),
                )
            }
        };
        self.request(Method::PUT, &path, Some(body)).await?;
        Ok(())
    }
    pub(super) async fn json(&self, path: &str) -> Result<Value> {
        Ok(serde_json::from_slice(&self.get(path).await?)?)
    }
    pub(super) async fn list(&self, kind: Kind) -> Result<Vec<Item>> {
        let path = match kind {
            Kind::Book => "/book/books",
            Kind::Comic => "/comic/series",
            Kind::Music => "/music/tracks",
            Kind::Video => "/video/videos",
        };
        let mut items = Vec::new();
        let mut page = 1;
        loop {
            let v = self
                .json(&format!("{path}?page={page}&page_size=100"))
                .await?;
            let rows = v
                .as_array()
                .or_else(|| v["items"].as_array())
                .context("无法识别媒体列表")?;
            for row in rows {
                items.push(Item::parse(kind, row)?);
            }
            if rows.is_empty() || items.len() as u64 >= v["total"].as_u64().unwrap_or_default() {
                break;
            }
            ensure!(v["page"].as_u64() == Some(page), "服务器返回的页码无效");
            page += 1;
        }
        items.sort_by(|a, b| b.created.cmp(&a.created));
        Ok(items)
    }
    pub async fn import(&self, path: &Path) -> Result<Kind> {
        ensure!(self.remote.is_none(), "请先切换到本机媒体库");
        let filename = path
            .file_name()
            .and_then(|x| x.to_str())
            .context("无效文件名")?;
        let kind = detect_media_kind(filename, "").context("无法识别文件类型")?;
        self.engine
            .import_media_from_path(kind, filename.into(), path)
            .await?;
        self.sync.notify_local_change();
        Ok(kind)
    }
    pub async fn chapters(&self, item: &Item) -> Result<Vec<Chapter>> {
        let id = item.id;
        let rows = match item.kind {
            Kind::Book => {
                if item.online {
                    self.json(&format!("/book/books/{id}/online/toc")).await?["chapters"].take()
                } else {
                    if item.format == "pdf" {
                        let data = self.get(&format!("/book/books/{id}/file")).await?;
                        return tokio::task::spawn_blocking(move || {
                            super::document::pdf_index(data)
                        })
                        .await?;
                    }
                    self.json(&format!("/book/books/{id}/toc")).await?
                }
            }
            Kind::Comic => self.json(&format!("/comic/series/{id}")).await?["chapters"].take(),
            _ => bail!("此媒体没有目录"),
        };
        let mut chapters = Vec::new();
        for (i, v) in rows.as_array().context("目录格式错误")?.iter().enumerate() {
            let section = if item.kind == Kind::Comic {
                Section::Pages(
                    v["id"].as_str().context("漫画缺少章节 ID")?.parse()?,
                    v["page_count"].as_u64().unwrap_or(1),
                )
            } else if item.online {
                Section::Tracked(v["index"].as_u64().unwrap_or(i as u64))
            } else if item.format == "epub" {
                Section::Html(v["href"].as_str().context("缺少章节路径")?.into())
            } else {
                Section::Text(v["index"].as_u64().unwrap_or(i as u64))
            };
            let title = v["title"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("第 {} 章", i + 1));
            chapters.push(Chapter { title, section });
        }
        ensure!(!chapters.is_empty(), "没有可阅读的章节");
        Ok(chapters)
    }
    pub async fn page(&self, id: Uuid, section: &Section, page: u64) -> Result<Page> {
        match section {
            Section::Tracked(index) => {
                let data = self
                    .json(&format!("/book/books/{id}/online/chapter/{index}"))
                    .await?;
                Ok(Page::Text(
                    data["content"].as_str().context("没有正文")?.into(),
                ))
            }
            Section::Text(index) => {
                let v = self
                    .json(&format!("/book/books/{id}/chapters/{index}"))
                    .await?;
                Ok(Page::Text(
                    v["content"].as_str().context("没有正文")?.to_string(),
                ))
            }
            Section::Html(href) => super::document::epub(self, id, href).await,
            Section::Pdf(bytes, i) => {
                let bytes = bytes.clone();
                let index = *i;
                tokio::task::spawn_blocking(move || super::document::render_pdf(bytes, index))
                    .await?
            }
            Section::Pages(chapter, _) => {
                let b = self
                    .get(&format!("/comic/chapters/{chapter}/pages/{page}"))
                    .await?;
                Ok(Page::Image(super::document::decode(b)?))
            }
        }
    }
    pub async fn thumbnail(&self, path: &str) -> Result<Bitmap> {
        let bytes = self.get(path).await?;
        tokio::task::spawn_blocking(move || {
            let mut reader =
                image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(64 * 1024 * 1024);
            reader.limits(limits);
            let pixels = reader.decode()?.thumbnail(360, 504).into_rgba8();
            Bitmap::from_rgba(pixels.width(), pixels.height(), pixels.into_raw())
                .context("无效封面")
        })
        .await?
    }
    pub(super) async fn media_response(
        &self,
        path: String,
        method: Method,
        range: Option<&axum::http::HeaderValue>,
    ) -> Result<axum::response::Response> {
        use axum::http::header;
        if !path.starts_with("/_app/")
            && let Some(remote) = &self.remote
        {
            let mut req = remote
                .http
                .request(method, format!("{}{path}", remote.base))
                .bearer_auth(&remote.token);
            if let Some(value) = range {
                req = req.header(header::RANGE, value);
            }
            let res = req.send().await?;
            let mut out = axum::http::Response::builder().status(res.status());
            for key in [
                header::CONTENT_LENGTH,
                header::CONTENT_RANGE,
                header::CONTENT_TYPE,
                header::ACCEPT_RANGES,
            ] {
                if let Some(value) = res.headers().get(&key) {
                    out = out.header(key, value);
                }
            }
            return Ok(out.body(Body::from_stream(res.bytes_stream()))?);
        }
        let token = self.engine.issue_auto_session().await?.token;
        let mut req = Request::builder()
            .method(method)
            .uri(if path.starts_with("/_app/") {
                path
            } else {
                format!("/api/v1{path}")
            })
            .header("host", "127.0.0.1")
            .header("Authorization", format!("Bearer {token}"));
        if let Some(value) = range {
            req = req.header(header::RANGE, value);
        }
        Ok(self
            .router
            .clone()
            .oneshot(req.body(Body::empty())?)
            .await?)
    }
    pub async fn play(&self, item: Item) -> Result<Player> {
        let id = item.id;
        let mut player = self.open_media(item.clone()).await?;
        player.media_id = Some(id);
        player.resume = item.position;
        player.metadata.artist = item.detail;
        player.metadata.cover = item.cover.map(|c| c.path.clone());
        player.metadata.source = item.tracking.map(|v| *v);
        if item.kind == Kind::Music
            && let Some(track) = &mut player.metadata.source
        {
            track["track_id"] = track["item_id"].clone();
            track["title"] = serde_json::json!(player.title);
            track["artist"] = serde_json::json!(player.metadata.artist);
            if player.metadata.cover.is_none() {
                player.metadata.cover = super::explore::music_cover_id(track);
            }
        }
        if item.kind == Kind::Video
            && self.remote.is_some()
            && let Ok(detail) = self.json(&format!("/video/videos/{id}")).await
        {
            use std::io::Write;
            for sub in super::connections::list(&detail, "subtitles")
                .iter()
                .take(16)
            {
                let key = super::connections::str_at(sub, "id");
                if !key.starts_with("ext-") {
                    continue;
                }
                if let Ok(data) = self
                    .get(&format!(
                        "/video/videos/{id}/subtitles/{}/raw",
                        super::connections::encode(key)
                    ))
                    .await
                    && let Ok(mut file) = tempfile::Builder::new()
                        .suffix(".srt")
                        .tempfile_in(&self.engine.temp_dir)
                    && file.write_all(&data).is_ok()
                {
                    player
                        .subtitles
                        .push((file, super::connections::str_at(sub, "label").to_owned()));
                }
            }
        }
        Ok(player)
    }
    async fn open_media(&self, item: Item) -> Result<Player> {
        let id = item.id;
        let video = item.kind == Kind::Video;
        if video && item.online {
            let result = self
                .json(&format!("/video/videos/{id}/online/play"))
                .await?;
            let path = super::explore::proxy(&result["proxy_stream_url"], Kind::Video)?;
            return self.stream(item.title, path, true).await;
        }
        if self.remote.is_some() || item.online {
            let path = if video {
                "video/videos"
            } else {
                "music/tracks"
            };
            return self
                .stream(
                    item.title,
                    format!("/{path}/{id}/stream?direct=true"),
                    video,
                )
                .await;
        }
        let url = {
            let target = if video {
                LocalMediaTarget::Video { video_id: id }
            } else {
                LocalMediaTarget::MusicTrack { track_id: id }
            };
            let report = self
                .engine
                .resolve_local_media_files(&[target])
                .await
                .map_err(anyhow::Error::msg)?;
            report
                .files
                .first()
                .context("找不到本地媒体文件")?
                .path
                .to_string_lossy()
                .into_owned()
        };
        Player::open(item.title, &url, video).map_err(anyhow::Error::msg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn import_and_open_comic() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("海风.cbz");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for page in ["01.png", "02.png"] {
            zip.start_file(page, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(include_bytes!("../../icons/128x128.png"))
                .unwrap();
        }
        zip.finish().unwrap();
        let c = Client::open(dir.path().join("data")).await.unwrap();
        c.import(&path).await.unwrap();
        let list = c.list(Kind::Comic).await.unwrap();
        let item = &list[0];
        let chapters = c.chapters(item).await.unwrap();
        let page = c.page(item.id, &chapters[0].section, 1).await.unwrap();
        assert!(matches!(page, Page::Image(_)));
        c.progress(item.id, &chapters[0].section, 1, 0, chapters.len())
            .await
            .unwrap();
        c.favorite(item).await.unwrap();
        assert!(c.list(Kind::Comic).await.unwrap()[0].favorite);
    }
    #[tokio::test]
    async fn import_switches_only_when_current_kind_is_absent() {
        use super::super::{Task, Update, execute};
        let dir = tempfile::tempdir().unwrap();
        let mut client = Client::open(dir.path().join("library")).await.unwrap();
        for (i, current) in [Kind::Music, Kind::Comic, Kind::Book]
            .into_iter()
            .enumerate()
        {
            let book = dir.path().join(format!("book{i}.txt"));
            std::fs::write(&book, format!("第一章 海边\n星光落在海面上。{i}")).unwrap();
            let comic = dir.path().join(format!("comic{i}.cbz"));
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&comic).unwrap());
            zip.start_file(
                format!("page{i}.png"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            std::io::Write::write_all(&mut zip, include_bytes!("../../icons/128x128.png")).unwrap();
            zip.finish().unwrap();
            let paths = vec![dir.path().join("unknown.xyz"), book, comic];
            let Update::Catalog {
                kind,
                items,
                errors,
                ..
            } = execute(&mut client, current, Task::Import(paths))
                .await
                .unwrap()
            else {
                panic!("missing import results")
            };
            assert_eq!(errors.len(), 1, "{errors:?}");
            assert_eq!(
                kind,
                if current == Kind::Comic {
                    Kind::Comic
                } else {
                    Kind::Book
                }
            );
            assert!(!items.is_empty());
            assert!(items.iter().all(|item| item.kind == kind));
        }
    }
    #[tokio::test]
    async fn read_imported_book_without_network() {
        let dir = tempfile::tempdir().unwrap();
        let c = Client::open(dir.path().join("data")).await.unwrap();
        let path = dir.path().join("山海.txt");
        std::fs::write(
            &path,
            "第一章 海边\n星光落在海面上。\n第二章 远山\n天亮了。",
        )
        .unwrap();
        c.import(&path).await.unwrap();
        let items = c.list(Kind::Book).await.unwrap();
        assert_eq!(items.len(), 1);
        c.favorite(&items[0]).await.unwrap();
        let chapters = c.chapters(&items[0]).await.unwrap();
        c.progress(items[0].id, &chapters[0].section, 1, 0, chapters.len())
            .await
            .unwrap();
        let updated = c.list(Kind::Book).await.unwrap();
        assert!(updated[0].favorite);
        assert_eq!(updated[0].resume, Some((None, 0)));
        let page = c.page(items[0].id, &chapters[0].section, 1).await.unwrap();
        assert!(matches!(page,Page::Text(s) if s.contains("星光")));
    }
}

#[cfg(test)]
mod remote_tests {
    use super::*;
    use axum::{
        Json,
        extract::Query,
        routing::{get, post},
    };
    use std::collections::HashMap;
    #[tokio::test]
    async fn remote_pagination_and_local_source_are_independent() {
        let logged_out = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = logged_out.clone();
        let app=Router::new().route("/api/v1/auth/login",post(||async{Json(json!({"token":"test-session"}))}))
        .route("/api/v1/auth/logout",post(move||async move{flag.store(true,std::sync::atomic::Ordering::SeqCst);}))
        .route("/api/v1/book/books",get(|Query(q):Query<HashMap<String,String>>|async move {
            let page=q["page"].parse::<usize>().unwrap();let rows=((page-1)*100..(page*100).min(207)).map(|n|json!({"id":Uuid::from_u128(n as u128),"metadata":{"title":format!("B{n}")},"format":"txt"})).collect::<Vec<_>>();
            Json(json!({"page":page,"total":207,"items":rows}))
        }));
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", socket.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let data = tempfile::tempdir().unwrap();
        let mut c = Client::open(data.path().to_owned()).await.unwrap();
        c.login(url, "reader".into(), String::new()).await.unwrap();
        let items = c.list(Kind::Book).await.unwrap();
        assert_eq!(items.len(), 207);
        assert_eq!(items.last().unwrap().title, "B206");
        assert!(c.json("/_app/sync/status").await.unwrap()["configured"] == false);
        c.local().await;
        assert!(logged_out.load(std::sync::atomic::Ordering::SeqCst));
        assert!(c.list(Kind::Book).await.unwrap().is_empty());
        server.abort();
    }
}
