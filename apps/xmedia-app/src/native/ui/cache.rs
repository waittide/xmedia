use super::*;
use anyhow::Result;
use explore::market;
use std::{fs, path::Path};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Category {
    Catalog,
    Chapters,
    Covers,
    Homes,
    Media,
}
#[derive(Default)]
struct Row {
    title: String,
    detail: String,
    bytes: u64,
}
#[derive(Default)]
struct Stats {
    catalogs: Vec<Row>,
    chapters: Vec<Row>,
}
#[derive(Default)]
pub(super) struct Cache {
    disk: Stats,
    media: Vec<Row>,
    covers: Vec<Row>,
    homes: Vec<Row>,
    scan: Option<Pending<Stats>>,
    offline: Option<Pending<Vec<Row>>>,
    expanded: Option<Category>,
    confirm: Option<Category>,
    warning: String,
}
fn size(n: u64) -> String {
    let (divisor, unit) = match n {
        0..=1023 => return format!("{n} B"),
        1024..=1048575 => (1024., "KB"),
        1048576..=1073741823 => (1048576., "MB"),
        _ => (1073741824., "GB"),
    };
    format!("{:.1} {unit}", n as f64 / divisor)
}
fn total(rows: &[Row]) -> u64 {
    rows.iter().map(|r| r.bytes).sum()
}
fn files(dir: &Path, len: usize) -> Result<Vec<PathBuf>> {
    if !dir.is_dir() || dir.is_symlink() {
        return Ok(vec![]);
    }
    let mut paths = vec![];
    for file in fs::read_dir(dir)? {
        let file = file?;
        let path = file.path();
        if file.file_type()?.is_file()
            && path.extension().is_some_and(|s| s == "json")
            && path
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            paths.push(path);
        }
    }
    Ok(paths)
}
fn inspect(data: &Path, account: &str, k: Kind, clear: Option<Category>) -> Result<Stats> {
    let mut stats = Stats::default();
    let dir = market::directory(data, account, k);
    if clear == Some(Category::Catalog) {
        for path in files(&dir, 64)? {
            fs::remove_file(path)?;
        }
    }
    for info in market::summaries(&dir)? {
        let date = chrono::DateTime::from_timestamp(info.saved, 0)
            .map(|t| {
                t.with_timezone(&chrono::Local)
                    .format("%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        stats.catalogs.push(Row {
            title: info.name,
            detail: format!("{} 个插件 · {date}", info.count),
            bytes: info.size,
        });
    }
    if k == Kind::Book && account == "本机媒体库" {
        let root = data.join("online_book_cache");
        if root.is_dir() && !root.is_symlink() {
            for sub in fs::read_dir(root)? {
                let sub = sub?;
                if !sub.file_type()?.is_dir()
                    || uuid::Uuid::parse_str(&sub.file_name().to_string_lossy()).is_err()
                {
                    continue;
                }
                for path in files(&sub.path(), 32)? {
                    if clear == Some(Category::Chapters) {
                        fs::remove_file(path)?;
                        continue;
                    }
                    let bytes = path.metadata()?.len();
                    let title = if bytes < 2 * 1024 * 1024 {
                        fs::read(&path)
                            .ok()
                            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                            .and_then(|v| v["title"].as_str().map(str::to_owned))
                    } else {
                        None
                    };
                    stats.chapters.push(Row {
                        title: title
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| "在线章节".into()),
                        bytes,
                        ..Default::default()
                    });
                }
            }
        }
    }
    Ok(stats)
}
async fn offline_rows(client: Client, k: Kind) -> Result<Vec<Row>> {
    let mut rows = vec![];
    for item in client.list(k).await? {
        let Some(mut meta) = item.offline else {
            continue;
        };
        if k == Kind::Comic {
            let data = client.json(&format!("/comic/series/{}", item.id)).await?;
            for ch in connections::list(&data, "chapters") {
                if ch["online_tracking"]["cached"] == true {
                    meta.cached += 1;
                    meta.bytes += ch["file_size"].as_u64().unwrap_or_default();
                }
            }
        }
        if meta.cached == 0 {
            continue;
        }
        let detail = match k {
            Kind::Book | Kind::Comic => format!(
                "{} / {} {}",
                meta.cached,
                meta.total,
                if k == Kind::Book { "章" } else { "话" }
            ),
            _ => item.detail,
        };
        rows.push(Row {
            title: item.title,
            detail,
            bytes: meta.bytes,
        });
    }
    Ok(rows)
}
impl Cache {
    fn rows(&self, category: Category) -> &[Row] {
        match category {
            Category::Catalog => &self.disk.catalogs,
            Category::Chapters => &self.disk.chapters,
            Category::Covers => &self.covers,
            Category::Homes => &self.homes,
            Category::Media => &self.media,
        }
    }
    fn poll(&mut self) {
        if let Some(result) = self.scan.as_ref().and_then(Pending::poll) {
            self.scan = None;
            match result {
                Ok(stats) => self.disk = stats,
                Err(e) => self.warning = format!("未能读取全部缓存 · {e}"),
            }
        }
        if let Some(result) = self.offline.as_ref().and_then(Pending::poll) {
            self.offline = None;
            match result {
                Ok(rows) => self.media = rows,
                Err(e) => self.warning = format!("无法获取离线清单 · {e}"),
            }
        }
    }
    fn group(
        &mut self,
        ui: &mut Ui<'_>,
        category: Category,
        label: &str,
        symbol: Icon,
        blocked: bool,
    ) -> bool {
        let t = ui.theme();
        let expanded = self.expanded == Some(category);
        let count = self.rows(category).len();
        let bytes = total(self.rows(category));
        let loading = match category {
            Category::Media => self.offline.is_some(),
            Category::Covers | Category::Homes => false,
            _ => self.scan.is_some(),
        };
        let mut clear = false;
        ui.column()
            .w_fill()
            .rounded(8)
            .bg_surface()
            .px(12)
            .children(|ui| {
                let height = style::row_height(ui) + 8.;
                let (btn, hit) = ui
                    .row()
                    .w_fill()
                    .items_center()
                    .min_h(height)
                    .gap(12)
                    .children_with_response(|ui| {
                        ui.icon(symbol).size(21).text_color(t.accent);
                        ui.column().w_fill().gap(4).children(|ui| {
                            ui.text(label).font_medium().w_fill().truncate();
                            let desc = if loading {
                                "正在统计".into()
                            } else if count == 0 {
                                "暂无缓存".into()
                            } else {
                                format!("{count} 项")
                            };
                            ui.text(desc).muted().text_size(13);
                        });
                        if loading {
                            ui.spinner();
                        } else {
                            ui.text(size(bytes)).text_size(14).tabular_nums(true);
                        }
                        ui.icon(if expanded {
                            Icon::ChevronDown
                        } else {
                            Icon::ChevronRight
                        })
                        .size(17)
                        .text_color(t.muted_foreground);
                        style::button_target(ui, label, height)
                    });
                if hit.clicked() || btn.clicked() {
                    self.expanded = (!expanded).then_some(category);
                    self.confirm = None;
                }
                if expanded {
                    ui.column().w_fill().pb(10).gap(6).children(|ui| {
                        if !loading && count == 0 {
                            ui.text(match category {
                                Category::Catalog => "首次打开商店后会保存目录。",
                                Category::Chapters => "在线预览过的章节会显示在这里。",
                                Category::Covers => "打开书架后自动加载封面。",
                                Category::Homes => "浏览插件后会在当前会话保留首页。",
                                Category::Media => "尚未缓存在线作品。",
                            })
                            .text_size(13)
                            .muted()
                            .w_fill();
                        }
                        if count > 0 && category != Category::Media {
                            if self.confirm == Some(category) {
                                ui.text(format!("清理{label}中的 {count} 项？")).w_fill();
                                ui.row().w_fill().gap(8).children(|ui| {
                                    if ui.button("取消").w_fill().clicked() {
                                        self.confirm = None;
                                    }
                                    clear = ui
                                        .button("确认清理")
                                        .w_fill()
                                        .disabled(blocked || loading)
                                        .clicked();
                                });
                            } else if ui
                                .button(format!("清理 {}", size(bytes)))
                                .icon(Icon::Trash)
                                .disabled(blocked || loading)
                                .w_fill()
                                .clicked()
                            {
                                self.confirm = Some(category);
                            }
                        }
                        for row in self.rows(category) {
                            ui.row()
                                .w_fill()
                                .items_center()
                                .min_h(38)
                                .gap(10)
                                .children(|ui| {
                                    ui.column().w_fill().gap(2).children(|ui| {
                                        ui.text(&row.title).text_size(14).w_fill().truncate();
                                        if !row.detail.is_empty() {
                                            ui.text(&row.detail)
                                                .text_size(12)
                                                .muted()
                                                .w_fill()
                                                .truncate();
                                        }
                                    });
                                    ui.text(size(row.bytes))
                                        .text_size(13)
                                        .muted()
                                        .tabular_nums(true);
                                });
                        }
                    });
                }
            });
        clear
    }
}
impl Library {
    fn scan_cache(&mut self, ui: &Ui<'_>, clear: Option<Category>) {
        let k = self.kind();
        self.cache.confirm = None;
        self.cache.scan = Some(self.worker.background(ui.waker(), move |c| async move {
            tokio::task::spawn_blocking(move || inspect(c.data_dir(), &c.source(), k, clear))
                .await?
        }));
    }
    pub(super) fn start_download(&mut self, ui: &mut Ui<'_>, k: Kind, task: Task) {
        if self.downloads.contains_key(&k) {
            ui.toast("当前类型已有缓存任务");
            return;
        }
        self.downloads.insert(
            k,
            self.worker
                .background(ui.waker(), move |mut client| async move {
                    let report = match execute(&mut client, k, task).await? {
                        Update::CacheReport(text) => text,
                        _ => "作品已缓存".into(),
                    };
                    Ok(report)
                }),
        );
        ui.toast("正在后台缓存");
    }
    pub(super) fn poll_downloads(&mut self, ui: &mut Ui<'_>) {
        let active = self.kind();
        let mut refresh = false;
        self.downloads.retain(|k, task| {
            let Some(result) = task.poll() else {
                return true;
            };
            let text = match result {
                Ok(report) => report,
                Err(e) => format!("缓存失败 · {e}"),
            };
            ui.toast(&text);
            if active == *k {
                if self.selection.active {
                    self.selection.report = text;
                }
                refresh = true;
            }
            false
        });
        if refresh && self.settings == SettingsPage::Cache {
            self.open_cache(ui);
        }
    }
    pub(super) fn open_cache(&mut self, ui: &Ui<'_>) {
        let k = self.kind();
        self.cache = Cache::default();
        self.cache.homes = self
            .market
            .home_sizes(k)
            .into_iter()
            .map(|(title, bytes)| Row {
                title,
                bytes,
                detail: "首页数据".into(),
            })
            .collect();
        self.cache.covers = self
            .art
            .decoded(&self.items)
            .into_iter()
            .chain(self.market.cover_sizes(k))
            .map(|(title, bytes)| Row {
                title,
                bytes,
                ..Default::default()
            })
            .collect();
        self.scan_cache(ui, None);
        self.cache.offline = Some(
            self.worker
                .background(ui.waker(), move |c| offline_rows(c, k)),
        );
    }
    pub(super) fn cache_page(&mut self, ui: &mut Ui<'_>) {
        let k = self.kind();
        let local = self.source == "本机媒体库";
        self.cache.poll();
        let t = ui.theme();
        ui.column().w_fill().gap(12).children(|ui| {
            ui.row().w_fill().items_center().gap(12).children(|ui| {
                ui.text(format!("{} · 本机缓存", domain(k).0))
                    .font_medium()
                    .w_fill();
                if ui
                    .button("刷新")
                    .icon(Icon::Refresh)
                    .ghost()
                    .disabled(self.cache.scan.is_some())
                    .clicked()
                {
                    self.open_cache(ui);
                }
            });
            let disk = total(&self.cache.disk.catalogs) + total(&self.cache.disk.chapters);
            let memory = total(&self.cache.homes) + total(&self.cache.covers);
            ui.row().w_fill().gap(8).children(|ui| {
                for (label, value) in [
                    (
                        "磁盘临时文件",
                        if self.cache.scan.is_some() {
                            "统计中".into()
                        } else {
                            size(disk)
                        },
                    ),
                    ("内存数据", size(memory)),
                ] {
                    ui.column()
                        .w_fill()
                        .px(12)
                        .py(10)
                        .rounded(8)
                        .bg(t.surface)
                        .gap(6)
                        .children(|ui| {
                            ui.text(label).muted().text_size(13).w_fill().truncate();
                            ui.text(value)
                                .text_size(20)
                                .font_semibold()
                                .tabular_nums(true)
                                .w_fill()
                                .truncate();
                        });
                }
            });
            if !self.cache.warning.is_empty() {
                ui.text(&self.cache.warning)
                    .w_fill()
                    .text_color(t.danger)
                    .line_clamp(3);
            }
            ui.column().w_fill().gap(style::ROW_GAP).children(|ui| {
                if self.cache.group(
                    ui,
                    Category::Catalog,
                    "商店目录",
                    Icon::Globe,
                    self.market.loading_any(k),
                ) {
                    self.market.evict(k);
                    self.scan_cache(ui, Some(Category::Catalog));
                }
                if k == Kind::Book
                    && local
                    && self
                        .cache
                        .group(ui, Category::Chapters, "在线章节", Icon::FileText, false)
                {
                    self.scan_cache(ui, Some(Category::Chapters));
                }
            });
            ui.column().w_fill().gap(style::ROW_GAP).children(|ui| {
                if self
                    .cache
                    .group(ui, Category::Homes, "插件首页内存", Icon::Globe, false)
                {
                    self.market.clear_homes(k);
                    self.cache.homes.clear();
                    self.cache.confirm = None;
                }
                if self
                    .cache
                    .group(ui, Category::Covers, "封面内存", Icon::Image, false)
                {
                    self.art.clear();
                    self.market.clear_covers(k);
                    for item in &mut self.items {
                        if let Some(c) = &mut item.cover {
                            *c = std::sync::Arc::new(client::Cover {
                                path: c.path.clone(),
                                requested: Default::default(),
                                bitmap: Default::default(),
                            });
                        }
                    }
                    self.cache.covers.clear();
                    self.cache.confirm = None;
                    ui.toast("已释放封面内存").success();
                }
            });
            ui.row().w_fill().items_center().children(|ui| {
                ui.text(if local {
                    "离线作品"
                } else {
                    "服务器离线作品"
                })
                .font_medium()
                .w_fill();
                if self.downloads.contains_key(&k) {
                    ui.spinner();
                    ui.text("缓存中").muted();
                } else if ui.button("选择作品").ghost().icon(Icon::Download).clicked() {
                    self.selection.active = true;
                    self.selection.cache_only = true;
                }
            });
            self.cache
                .group(ui, Category::Media, "已缓存作品", Icon::Archive, false);
            ui.text("清理临时文件不会删除离线作品或已安装的插件。")
                .muted()
                .text_size(13)
                .w_fill();
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clear_catalog_preserves_other_accounts_kinds_and_unrelated_files() {
        let d = tempfile::tempdir().unwrap();
        let dir = market::directory(d.path(), "user", Kind::Book);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join(format!("{}.json", "e".repeat(64)));
        fs::write(&file, b"{}").unwrap();
        fs::write(dir.join("keep.txt"), b"x").unwrap();
        for (a, k) in [("other", Kind::Book), ("user", Kind::Music)] {
            inspect(d.path(), a, k, Some(Category::Catalog)).unwrap();
            assert!(file.exists());
        }
        inspect(d.path(), "user", Kind::Book, Some(Category::Catalog)).unwrap();
        assert!(!file.exists());
        assert!(dir.join("keep.txt").exists());
    }
}
