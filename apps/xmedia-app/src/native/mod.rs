mod client;
fn back(ui: &mut cpui::Ui<'_>) -> bool {
    #[cfg(target_os = "android")]
    if picker::BACK.swap(false, std::sync::atomic::Ordering::AcqRel) {
        return true;
    }
    ui.back_pressed() || (ui.key_pressed(cpui::Key::Escape) && ui.take_key(cpui::Key::Escape))
}
mod collections;
mod connections;
mod detail;
mod discussion;
mod document;
mod explore;
mod manage;
#[cfg(any(target_os = "ios", target_os = "android"))]
mod picker;
mod playback;
mod reading;
mod rules;
mod session;
mod speech;
mod stream;
mod style;
mod ui;

use crate::mpv::Player;
use client::{Chapter, Client, Item, Page, Section};
use cpui::{Bitmap, Color, Locale, Options, Theme, Waker};
use std::{path::PathBuf, sync::mpsc};

fn options(data: &std::path::Path) -> Options {
    let options = Options::new("XMedia")
        .size(1200, 800)
        .min_size(320, 440)
        .locale(Locale::zh_cn());
    style::Style::load(data).configure(options)
}
fn theme(dark: bool) -> Theme {
    let mut t = if dark { Theme::dark() } else { Theme::light() }
        .with_radius(6)
        .with_font_size(15);
    let tone = |day, night| Color::hex(if dark { night } else { day });
    t.background = tone(0xf7f8fa, 0x101113);
    t.surface = tone(0xffffff, 0x18191c);
    t.muted = tone(0xeef0f3, 0x27292e);
    t.foreground = tone(0x18191b, 0xf2f3f5);
    t.muted_foreground = tone(0x555d67, 0xadb2bb);
    t.border = tone(0xe5e7eb, 0x2d2f34);
    t.secondary = tone(0xdde7ff, 0x263d64);
    t.secondary_foreground = tone(0x171d32, 0xdde2f9);
    let mobile = cfg!(any(target_os = "ios", target_os = "android"));
    t.row_height = if mobile { 48. } else { 42. };
    t.control_height = if mobile { 46. } else { 36. };
    t.control_height_sm = 32.;
    t.control_height_lg = 48.;
    t.with_accent(tone(0x485e96, 0xb1c6ff))
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub(super) fn desktop() -> anyhow::Result<()> {
    let root = std::env::var_os("XMEDIA_APP_DATA_DIR")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::data_dir().map(|d| d.join("app.xmedia.client")))
        .ok_or_else(|| anyhow::anyhow!("找不到应用数据目录"))?;
    cpui::run(options(&root), ui::Library::new(root)).map_err(|e| anyhow::anyhow!("{e}"))
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(android: cpui::AndroidApp) {
    crate::init_tracing();
    let Some(data) = android.internal_data_path() else {
        tracing::error!("Android data directory unavailable");
        return;
    };
    let mut options = options(&data);
    if options.fonts.ui.is_empty() {
        for path in picker::paths(&android, "systemFonts").unwrap_or_default() {
            options = options.font(cpui::FontSpec::Path(path));
        }
    }
    if let Err(e) = cpui::run(android.clone(), options, ui::Library::new(data, android)) {
        tracing::error!("{e}");
    }
}

#[cfg(target_os = "ios")]
#[unsafe(no_mangle)]
extern "C" fn xmedia_main() {
    crate::init_tracing();
    let Some(home) = std::env::var_os("HOME") else {
        return;
    };
    let data = PathBuf::from(home).join("Library/Application Support/app.xmedia.client");
    if let Err(e) = cpui::run(options(&data), ui::Library::new(data)) {
        tracing::error!("{e}");
    }
}

// Independent work never occupies the serial command/response slot. Each
// caller owns its result channel; dropping it detaches that view from late replies.
type Background = Box<dyn FnOnce(&tokio::runtime::Runtime, Client) + Send>;
struct Pending<T>(mpsc::Receiver<anyhow::Result<T>>);
impl<T> Pending<T> {
    fn poll(&self) -> Option<anyhow::Result<T>> {
        match self.0.try_recv() {
            Ok(value) => Some(value),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(anyhow::anyhow!("后台任务已中断"))),
        }
    }
}
enum Command {
    Background(Background),
    Run(client::Kind, Task),
    Find(reading::search::Request),
    Flush(mpsc::Sender<()>),
    Record(axum::http::Method, String, serde_json::Value),
    Cover(std::sync::Weak<client::Cover>),
}

enum Task {
    Refresh,
    Storage(String),
    ImportFont(PathBuf, bool),
    CacheMany(Vec<uuid::Uuid>),
    Batch(Vec<Item>, Option<bool>),
    Detail(Box<detail::Request>),
    Manage(Box<manage::Request>),
    Online(client::Kind, Box<explore::Action>),
    Collection(client::Kind, collections::Action),
    RestoreQueue,
    Marks(
        String,
        Option<(axum::http::Method, String, serde_json::Value)>,
    ),
    Host(Box<connections::Action>),
    Local,
    Login(String, String, String),
    Import(Vec<PathBuf>),
    #[cfg(any(target_os = "ios", target_os = "android"))]
    Picked(PathBuf),
    Open(Item),
    Read(uuid::Uuid, Section, u64, usize, usize, bool),
    Favorite(Item),
}
enum Update {
    Storage,
    Font(PathBuf),
    CacheReport(String),
    Detail(detail::ResultView),
    Management(manage::Panel, serde_json::Value, serde_json::Value, bool),
    Online(client::Kind, Box<explore::View>),
    Tracked,
    Collection(client::Kind, collections::Response),
    Marks(serde_json::Value),
    Queue(Vec<Item>, Box<Player>),
    Settings(Box<connections::Snapshot>, String),
    Browser(connections::Browse, serde_json::Value),
    Catalog {
        kind: client::Kind,
        source: String,
        items: Vec<Item>,
        errors: Vec<String>,
    },
    Contents(Item, Vec<Chapter>),
    Page(Page, usize, u64, Option<String>),
    Favorite(uuid::Uuid, bool),
    Playing(Player),
}

async fn execute(client: &mut Client, kind: client::Kind, task: Task) -> anyhow::Result<Update> {
    let mut errors = Vec::new();
    let mut imported = None;
    match task {
        Task::Marks(path, mutation) => {
            if let Some((method, url, data)) = mutation {
                client.request(method, &url, Some(data)).await?;
            }
            return Ok(Update::Marks(client.json(&path).await?));
        }
        Task::Refresh => (),
        Task::ImportFont(path, temporary) => {
            let imported = style::import_font(client.data_dir(), &path);
            if temporary {
                let _ = tokio::fs::remove_file(&path).await;
                #[cfg(target_os = "android")]
                if let Some(dir) = path.parent() {
                    let _ = tokio::fs::remove_dir(dir).await;
                }
            }
            return Ok(Update::Font(imported?));
        }
        Task::Storage(storage_dir) => {
            #[cfg(target_os = "android")]
            if storage_dir.starts_with("content://") {
                client.config.set_storage_dir(Some(storage_dir))?;
                return Ok(Update::Storage);
            }
            client
                .request(
                    axum::http::Method::PUT,
                    "/_app/storage",
                    Some(serde_json::json!({"storage_dir":storage_dir})),
                )
                .await?;
            return Ok(Update::Storage);
        }
        Task::Batch(items, favorite) => {
            for mut item in items {
                let result = if let Some(value) = favorite {
                    item.favorite = !value;
                    client.favorite(&item).await
                } else {
                    detail::execute(client, detail::Request::Delete(item.clone()))
                        .await
                        .map(|_| ())
                };
                if let Err(e) = result {
                    errors.push(format!("{} · {e}", item.title));
                }
            }
        }
        Task::CacheMany(ids) => {
            let n = ids.len();
            let mut failures = Vec::new();
            for id in ids {
                if let Err(e) =
                    explore::execute(client, kind, explore::Action::Cache(id.to_string())).await
                {
                    failures.push(e.to_string());
                }
            }
            let mut report = format!("已处理 {} / {n} 项在线作品", n - failures.len());
            if let Some(message) = failures.first() {
                report.push_str(&format!(" · {message}"));
            }
            return Ok(Update::CacheReport(report));
        }
        Task::Detail(req) => {
            let res = detail::execute(client, *req).await?;
            if !matches!(res, detail::ResultView::Refresh) {
                return Ok(Update::Detail(res));
            }
        }
        Task::Manage(request) => return manage::execute(client, *request).await,
        Task::Online(k, action) => return explore::execute(client, k, *action).await,
        Task::Collection(kind, action) => return collections::execute(client, kind, action).await,
        Task::RestoreQueue => {
            let queue = client.json("/music/play-queue").await?;
            let items = connections::list(&queue, "tracks")
                .iter()
                .map(|v| Item::parse(client::Kind::Music, v))
                .collect::<anyhow::Result<Vec<_>>>()?;
            let id = connections::str_at(&queue, "current_track_id");
            let mut track = items
                .iter()
                .find(|i| i.id.to_string() == id)
                .or_else(|| items.first())
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("暂无可恢复的播放队列"))?;
            track.position = queue["position_ms"].as_u64().unwrap_or(0) / 1000;
            return Ok(Update::Queue(items, Box::new(client.play(track).await?)));
        }
        Task::Host(a) => return connections::execute(client, *a).await,
        Task::Local => client.local().await,
        Task::Login(url, user, password) => client.login(url, user, password).await?,
        #[cfg(any(target_os = "ios", target_os = "android"))]
        Task::Picked(path) => {
            let result = client.import(&path).await;
            let _ = tokio::fs::remove_file(&path).await;
            #[cfg(target_os = "android")]
            if let Some(parent) = path.parent() {
                let _ = tokio::fs::remove_dir(parent).await;
            }
            imported = Some(result?);
        }
        Task::Import(paths) => {
            for path in paths {
                match client.import(&path).await {
                    Ok(domain) => {
                        if imported.is_none() || domain == kind {
                            imported = Some(domain);
                        }
                    }
                    Err(e) => errors.push(format!("{} · {e}", path.display())),
                }
            }
        }
        Task::Open(item) => match item.kind {
            client::Kind::Book | client::Kind::Comic => {
                let chapters = client.chapters(&item).await?;
                return Ok(Update::Contents(item, chapters));
            }
            _ => return Ok(Update::Playing(client.play(item).await?)),
        },
        Task::Favorite(item) => {
            client.favorite(&item).await?;
            return Ok(Update::Favorite(item.id, !item.favorite));
        }
        Task::Read(id, section, num, index, total, spread) => {
            let mut page = client.page(id, &section, num).await?;
            if spread
                && matches!(section,Section::Pages(_,pages) if num<pages)
                && let Page::Image(second) = client.page(id, &section, num + 1).await?
                && let Page::Image(first) = page
            {
                page = Page::Spread(first, second);
            }
            let warning = client
                .progress(id, &section, num, index, total)
                .await
                .err()
                .map(|e| format!("未保存进度 · {e}"));
            return Ok(Update::Page(page, index, num, warning));
        }
    }
    let kind = imported.unwrap_or(kind);
    let items = client.list(kind).await.unwrap_or_else(|e| {
        errors.push(e.to_string());
        Vec::new()
    });
    Ok(Update::Catalog {
        kind,
        source: client.source(),
        items,
        errors,
    })
}

struct Worker {
    notices: mpsc::Receiver<String>,
    commands: mpsc::Sender<(Command, Waker)>,
    updates: mpsc::Receiver<anyhow::Result<Update>>,
}
impl Worker {
    fn background<T, F>(
        &self,
        waker: Waker,
        work: impl FnOnce(Client) -> F + Send + 'static,
    ) -> Pending<T>
    where
        T: Send + 'static,
        F: std::future::Future<Output = anyhow::Result<T>> + Send + 'static,
    {
        let (send, receive) = mpsc::channel();
        let wake = waker.clone();
        let job = Command::Background(Box::new(move |runtime, client| {
            runtime.spawn(async move {
                let result = work(client).await;
                if send.send(result).is_ok() {
                    wake.wake();
                }
            });
        }));
        let _ = self.commands.send((job, waker));
        Pending(receive)
    }
    fn start(data: PathBuf, #[cfg(target_os = "android")] android: cpui::AndroidApp) -> Self {
        let (commands, requests) = mpsc::channel::<(Command, Waker)>();
        let (responses, updates) = mpsc::channel();
        let (notify, notices) = mpsc::channel();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build();
            let mut client = None;
            let permits = std::sync::Arc::new(tokio::sync::Semaphore::new(3));
            for (command, waker) in requests {
                let (kind, task) = match command {
                    Command::Run(kind, task) => (kind, task),
                    Command::Flush(ack) => {
                        let _ = ack.send(());
                        continue;
                    }
                    Command::Record(method, path, body) => {
                        if let (Ok(rt), Some(c)) = (&runtime, &client)
                            && let Err(e) =
                                rt.block_on(Client::request(c, method, &path, Some(body)))
                        {
                            let _ = notify.send(format!("保存失败 · {e}"));
                            waker.wake();
                        }
                        continue;
                    }
                    Command::Background(job) => {
                        if let (Ok(rt), Some(c)) = (&runtime, &client) {
                            job(rt, Client::clone(c));
                        } else {
                            drop(job);
                            waker.wake();
                        }
                        continue;
                    }
                    Command::Find(request) => {
                        if let (Ok(rt), Some(client)) = (&runtime, &client) {
                            rt.spawn(request.run(Client::clone(client), waker));
                        }
                        continue;
                    }
                    Command::Cover(cover) => {
                        if let (Ok(rt), Some(client)) = (&runtime, &client) {
                            let permits = permits.clone();
                            let client: Client = Client::clone(client);
                            rt.spawn(async move {
                                let Ok(_permit) = permits.acquire().await else {
                                    return;
                                };
                                if let Some(cover) = cover.upgrade() {
                                    let image = client.thumbnail(&cover.path).await.ok();
                                    let _ = cover.bitmap.set(image);
                                    waker.wake();
                                }
                            });
                        }
                        continue;
                    }
                };
                let result = match &runtime {
                    Ok(rt) => rt.block_on(async {
                        if client.is_none() {
                            let opened = Client::open(data.clone()).await?;
                            #[cfg(target_os = "android")]
                            opened.connect_tree(android.clone(), notify.clone(), waker.clone());
                            client = Some(opened);
                        }
                        execute(client.as_mut().unwrap(), kind, task).await
                    }),
                    Err(e) => Err(anyhow::anyhow!("{e}")),
                };
                if responses.send(result).is_err() {
                    break;
                }
                waker.wake();
            }
        });
        Self {
            commands,
            updates,
            notices,
        }
    }
}
