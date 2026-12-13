//! Catalogues are public plugin metadata, never auth responses or settings.
use super::*;
use crate::native::{Pending, Worker, connections::encode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

fn digest(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}
pub(in crate::native) fn directory(root: &Path, source: &str, k: Kind) -> PathBuf {
    root.join("native_market_v1")
        .join(digest(source))
        .join(k.as_str())
}
fn key(address: &str, repos: &[String]) -> String {
    if address.is_empty() {
        digest(&format!("all\n{}", repos.join("\n")))
    } else {
        digest(address)
    }
}
#[derive(Serialize, Deserialize)]
struct Catalog {
    saved: i64,
    data: Value,
}
#[derive(Default)]
struct Slot {
    value: Option<Catalog>,
    pending: Option<Pending<Catalog>>,
    error: Option<String>,
}
#[derive(Default)]
pub(in crate::native) struct Market {
    catalogs: HashMap<(Kind, String), Slot>,
    pub(super) covers: browse::Covers,
    pub(in crate::native) stores: Option<Vec<String>>,
    stores_task: Option<Pending<Vec<String>>>,
    installs: Vec<Install>,
    changes: Vec<Change>,
    pub(super) homes: HashMap<(Kind, String), Home>,
    pub(super) signed_in: std::collections::HashSet<String>,
}
pub(super) struct Home {
    pub data: Value,
    pub title: String,
    pub size: u64,
}
struct Change {
    kind: Kind,
    key: String,
    id: uuid::Uuid,
    task: Pending<Update>,
}
struct Install {
    kind: Kind,
    url: String,
    task: Pending<Value>,
}
fn valid(v: &Value) -> bool {
    v["plugins"].is_array() && v["repos"].is_array() && list(v, "errors").is_empty()
}
fn error_text(error: &Value) -> String {
    let text = str_at(error, "error");
    if text.contains("failed to lookup") || text.contains("error sending request") {
        "无法连接商店，请检查网络".into()
    } else if text.is_empty() {
        "商店目录无效".into()
    } else {
        text.chars().take(140).collect()
    }
}
async fn fetch(
    path: PathBuf,
    refresh: bool,
    request: impl std::future::Future<Output = Result<Value>>,
) -> Result<Catalog> {
    if !refresh
        && let Ok(bytes) = tokio::fs::read(&path).await
        && let Ok(catalog) = serde_json::from_slice::<Catalog>(&bytes)
        && valid(&catalog.data)
    {
        return Ok(catalog);
    }
    let data = request.await?;
    if !valid(&data) {
        if list(&data, "plugins").is_empty() {
            anyhow::bail!("{}", error_text(&data["errors"][0]));
        }
        // A partial aggregate must not replace a previously complete cache.
        return Ok(Catalog { data, saved: 0 });
    }
    let catalog = Catalog {
        saved: chrono::Utc::now().timestamp(),
        data,
    };
    tokio::task::spawn_blocking(move || -> Result<Catalog> {
        let bytes = serde_json::to_vec(&catalog)?;
        std::fs::create_dir_all(path.parent().context("无效缓存路径")?)?;
        crate::atomic_fs::write_private_file_atomic(&path, &bytes)?;
        Ok(catalog)
    })
    .await?
}
impl Market {
    fn id(&self, k: Kind, address: &str) -> (Kind, String) {
        (k, key(address, self.stores.as_deref().unwrap_or_default()))
    }
    pub(super) fn load(
        &mut self,
        ui: &Ui<'_>,
        worker: &Worker,
        k: Kind,
        address: String,
        refresh: bool,
    ) {
        let id = self.id(k, &address);
        let hash = id.1.clone();
        let slot = self.catalogs.entry(id).or_default();
        if slot.pending.is_some() || (!refresh && slot.value.is_some()) {
            return;
        }
        slot.error = None;
        slot.pending = Some(worker.background(ui.waker(), move |c| async move {
            let path = directory(c.data_dir(), &c.source(), k).join(format!("{hash}.json"));
            let body =
                json!({"domain":k.as_str(),"repo_url":(!address.is_empty()).then_some(address)});
            fetch(path, refresh, post(&c, "/plugins/repos/catalog", body)).await
        }));
    }
    pub(super) fn show<'a>(&'a self, ui: &mut Ui<'_>, k: Kind, address: &str) -> Option<&'a Value> {
        let slot = self.catalogs.get(&self.id(k, address))?;
        if slot.pending.is_some() && slot.value.is_none() {
            ui.row().w_fill().gap(8).items_center().children(|ui| {
                ui.spinner();
                ui.text("正在加载商店").muted().text_size(13);
            });
        }
        if let Some(error) = &slot.error
            && slot.value.is_none()
        {
            let tint = ui.theme().danger;
            ui.text(error).w_fill().line_clamp(3).text_color(tint);
        }
        slot.value.as_ref().map(|c| &c.data)
    }
    pub(super) fn timestamp(&self, k: Kind, address: &str) -> Option<String> {
        let saved = self
            .catalogs
            .get(&self.id(k, address))?
            .value
            .as_ref()?
            .saved;
        (saved != 0)
            .then(|| chrono::DateTime::from_timestamp(saved, 0))
            .flatten()
            .map(|time| {
                time.with_timezone(&chrono::Local)
                    .format("%m-%d %H:%M")
                    .to_string()
            })
    }
    pub(super) fn loading(&self, k: Kind, address: &str) -> bool {
        self.catalogs
            .get(&self.id(k, address))
            .is_some_and(|s| s.pending.is_some())
    }
    pub(in crate::native) fn loading_any(&self, k: Kind) -> bool {
        self.catalogs
            .iter()
            .any(|((kind, _), slot)| *kind == k && slot.pending.is_some())
    }
    pub(in crate::native) fn cover_sizes(&self, k: Kind) -> Vec<(String, u64)> {
        self.covers.inventory(k)
    }
    pub(in crate::native) fn clear_covers(&mut self, k: Kind) {
        self.covers.clear(k);
    }
    pub(in crate::native) fn home_sizes(&self, k: Kind) -> Vec<(String, u64)> {
        self.homes
            .iter()
            .filter(|((kind, _), _)| *kind == k)
            .map(|(_, home)| (home.title.clone(), home.size))
            .collect()
    }
    pub(in crate::native) fn clear_homes(&mut self, k: Kind) {
        self.homes.retain(|(kind, _), _| *kind != k);
    }
    pub(in crate::native) fn evict(&mut self, k: Kind) {
        self.catalogs.retain(|(kind, _), _| *kind != k);
    }
    pub(super) fn installing(&self, k: Kind, url: &str) -> bool {
        self.installs.iter().any(|i| i.kind == k && i.url == url)
    }
    pub(in crate::native) fn install(
        &mut self,
        ui: &Ui<'_>,
        worker: &Worker,
        k: Kind,
        body: Value,
    ) {
        let url = str_at(&body["items"][0], "download_url").to_owned();
        if self.installing(k, &url) {
            return;
        }
        let task = worker.background(ui.waker(), move |c| async move {
            post(&c, "/plugins/repos/install", body).await
        });
        self.installs.push(Install { kind: k, url, task });
    }
    pub(super) fn changing(&self, k: Kind, key: &str) -> bool {
        self.changes
            .iter()
            .any(|c| c.key == key && (c.kind == k || key == "stores"))
    }
    pub(super) fn change(
        &mut self,
        ui: &Ui<'_>,
        worker: &Worker,
        k: Kind,
        action: Action,
    ) -> Option<uuid::Uuid> {
        let key = match &action {
            Action::Reorder(_) => "order".into(),
            Action::Plugin(_, path, _) => path.clone(),
            Action::Stores(_) => {
                self.stores_task = None;
                "stores".into()
            }
            _ => return None,
        };
        if self.changing(k, &key) {
            return None;
        }
        let id = uuid::Uuid::new_v4();
        let task = worker.background(
            ui.waker(),
            move |c| async move { execute(&c, k, action).await },
        );
        self.changes.push(Change {
            kind: k,
            key,
            id,
            task,
        });
        Some(id)
    }
    pub(super) fn loading_stores(&self) -> bool {
        self.stores_task.is_some()
    }
    pub(super) fn load_stores(&mut self, ui: &Ui<'_>, worker: &Worker) {
        if !self.loading_stores() && !self.changes.iter().any(|c| c.key == "stores") {
            self.stores_task = Some(worker.background(ui.waker(), |c| async move {
                let mut response = c.json("/plugins/repos").await?;
                Ok(serde_json::from_value(response["repos"].take())?)
            }));
        }
    }
    pub(in crate::native) fn poll(&mut self, ui: &mut Ui<'_>, k: Kind, explore: &mut Explore) {
        if let Some(result) = self.stores_task.as_ref().and_then(Pending::poll) {
            self.stores_task = None;
            match result {
                Ok(repos) => {
                    self.stores = Some(repos);
                }
                Err(e) => {
                    ui.toast(format!("读取商店失败 · {e}")).danger();
                }
            }
        }
        for slot in self.catalogs.values_mut().filter(|s| s.pending.is_some()) {
            if let Some(result) = slot.pending.as_ref().and_then(Pending::poll) {
                slot.pending = None;
                match result {
                    Ok(value) if value.saved == 0 && slot.value.is_some() => {
                        slot.error = Some(error_text(&value.data["errors"][0]))
                    }
                    Ok(value) => slot.value = Some(value),
                    Err(e) => slot.error = Some(e.to_string()),
                }
                if slot.value.is_some()
                    && let Some(error) = &slot.error
                {
                    ui.toast(format!("刷新失败，保留上次缓存 · {error}"))
                        .danger();
                }
            }
        }
        self.changes.retain(|job| {
            let Some(result) = job.task.poll() else {
                return true;
            };
            let same_page = explore.manager.saving == Some(job.id);
            if same_page {
                explore.manager.saving = None;
            }
            match result {
                Ok(Update::Online(kind, view)) => match *view {
                    View::Reordered(ids) => {
                        if k == kind {
                            order::apply(&mut explore.sources, &ids);
                            if same_page {
                                explore.management_back();
                            }
                        }
                        ui.toast("插件顺序已保存").success();
                    }
                    View::Stores(repos) => {
                        self.stores = Some(repos.clone());
                        if same_page {
                            explore.manager.set_stores(repos);
                        }
                        ui.toast("商店地址已保存").success();
                    }
                    View::Sources(sources, note) => {
                        self.homes.retain(|(domain, _), _| *domain != kind);
                        self.signed_in
                            .retain(|id| format!("/plugins/{}", encode(id)) != job.key);
                        if k == kind {
                            // A concurrent install may be newer than this list snapshot.
                            let changed = sources.as_array().into_iter().flatten();
                            if job.key.starts_with("/plugins/import?") {
                                for source in changed {
                                    explore.merge_source(source.clone());
                                }
                            } else if let Some(row) = changed.clone().find(|s| {
                                format!("/plugins/{}", encode(str_at(s, "id"))) == job.key
                            }) {
                                explore.merge_source(row.clone());
                            } else if let Some(rows) = explore.sources.as_array_mut() {
                                rows.retain(|s| {
                                    format!("/plugins/{}", encode(str_at(s, "id"))) != job.key
                                });
                            }
                            if same_page {
                                explore.manager.changed();
                            }
                            if !explore.source.is_empty()
                                && !explore
                                    .sources
                                    .as_array()
                                    .into_iter()
                                    .flatten()
                                    .any(|s| s["id"] == explore.source && s["enabled"] == true)
                            {
                                explore.source.clear();
                            }
                        }
                        ui.toast(note).success();
                    }
                    _ => (),
                },
                Err(e) => {
                    ui.toast(format!("保存失败 · {e}")).danger();
                }
                _ => (),
            }
            false
        });
        self.installs.retain(|job| {
            let Some(result) = job.task.poll() else {
                return true;
            };
            match result {
                Ok(report) => {
                    for source in list(&report, "sources") {
                        self.homes
                            .remove(&(job.kind, str_at(source, "id").to_owned()));
                        if job.kind == k {
                            explore.merge_source(source.clone());
                        }
                    }
                    let name = title(&report["sources"][0]);
                    let verb = if report["updated_count"].as_u64().unwrap_or(0) > 0 {
                        "已更新"
                    } else {
                        "已安装"
                    };
                    ui.toast(format!("{verb} · {name}")).success();
                }
                Err(e) => {
                    ui.toast(format!("插件安装失败 · {e}")).danger();
                }
            }
            false
        });
    }
}

pub(in crate::native) struct Summary {
    pub name: String,
    pub count: usize,
    pub size: u64,
    pub saved: i64,
}
pub(in crate::native) fn summaries(dir: &Path) -> Result<Vec<Summary>> {
    let mut rows = vec![];
    if !dir.exists() {
        return Ok(rows);
    }
    for entry in std::fs::read_dir(dir)? {
        let file = entry?;
        let path = file.path();
        if path.extension().is_none_or(|e| e != "json") || !file.file_type()?.is_file() {
            continue;
        }
        let bytes = std::fs::read(&path)?;
        let mut row = Summary {
            name: "无效商店缓存".into(),
            count: 0,
            size: bytes.len() as u64,
            saved: 0,
        };
        if let Ok(catalog) = serde_json::from_slice::<Catalog>(&bytes) {
            let repos = list(&catalog.data, "repos");
            row.name = if repos.len() > 1 {
                "全部商店".into()
            } else {
                repos
                    .first()
                    .and_then(|r| r["name"].as_str())
                    .unwrap_or("插件商店")
                    .to_owned()
            };
            row.count = list(&catalog.data, "plugins").len();
            row.saved = catalog.saved;
        }
        rows.push(row);
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.saved));
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn reuse_disk_until_refresh_and_keep_last_good_response() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = directory(tmp.path(), "user", Kind::Book);
        let path = dir.join("demo.json");
        assert_ne!(dir, directory(tmp.path(), "user", Kind::Music));
        assert_ne!(dir, directory(tmp.path(), "other", Kind::Book));
        assert_ne!(key("", &["a".into()]), key("", &["b".into()]));
        let response = json!({"repos":[{"name":"demo"}],"plugins":[{"id":"a"}],"errors":[]});
        fetch(path.clone(), false, async { Ok(response.clone()) })
            .await
            .unwrap();
        assert_eq!(
            fetch(path.clone(), false, async { panic!("cache hit fetched") })
                .await
                .unwrap()
                .data,
            response
        );
        assert!(
            fetch(path.clone(), true, async {
                Ok(json!({"errors":[{"error":"offline"}]}))
            })
            .await
            .is_err()
        );
        assert_eq!(
            fetch(path.clone(), false, async { panic!() })
                .await
                .unwrap()
                .data,
            response
        );
        let next = json!({"repos":[],"plugins":[],"errors":[]});
        assert_eq!(
            fetch(path, true, async { Ok(next.clone()) })
                .await
                .unwrap()
                .data,
            next
        );
        assert_eq!(summaries(&dir).unwrap()[0].count, 0);
    }
}
