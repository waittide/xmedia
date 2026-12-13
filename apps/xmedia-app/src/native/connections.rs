//! The standalone service API is shared with the headless client tests.
use super::{
    Task, Update,
    client::{Client, Item, Kind},
};
use anyhow::{Result, ensure};
use axum::http::Method;
use cpui::{IconName as Icon, Ui};
use serde_json::{Value, json};

#[derive(Clone)]
pub enum Action {
    Status,
    Submit(Method, String, Value),
    Browse(Browse),
    Stream(String, String, bool),
    Import(String, Value),
}
#[derive(Clone, Default)]
pub struct Browse {
    base: String,
    name: String,
    query: String,
    sub: String,
    offset: u64,
}
impl Browse {
    fn url(&self) -> String {
        let q = encode(&self.query);
        let base = &self.base;
        let sub = encode(&self.sub);
        let offset = self.offset;
        if base.starts_with("/_app/opds/") {
            let mut path = format!("{base}/browse?q={q}");
            if !sub.is_empty() {
                path.push_str(&format!("&url={sub}"));
            }
            path
        } else if base.starts_with("/_app/subsonic/") {
            if !sub.is_empty() {
                format!("{base}/albums/{sub}")
            } else if !q.is_empty() {
                format!("{base}/search?q={q}")
            } else {
                format!("{base}/albums?size=40&offset={offset}")
            }
        } else if sub.is_empty() {
            format!("{base}/items?q={q}&limit=40&offset={offset}")
        } else {
            format!("{base}/shows/{sub}")
        }
    }
}
pub fn encode(value: &str) -> String {
    percent_encoding::utf8_percent_encode(value, percent_encoding::NON_ALPHANUMERIC).to_string()
}
pub fn str_at<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
pub fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map(Vec::as_slice).unwrap_or_default()
}

pub struct Snapshot {
    repos: Value,
    sync: Value,
}
impl Snapshot {
    pub async fn load(c: &Client) -> Result<Self> {
        let (repos, sync) =
            tokio::try_join!(c.json("/_app/repositories"), c.json("/_app/sync/status"))?;
        Ok(Self { repos, sync })
    }
}
pub async fn execute(c: &Client, action: Action) -> Result<Update> {
    let mut note = String::new();
    match action {
        Action::Status => (),
        Action::Submit(method, path, body) => {
            let bytes = c.request(method, &path, Some(body)).await?;
            let v: Value = serde_json::from_slice(&bytes).unwrap_or_default();
            ensure!(
                v["ok"] != false,
                "{}",
                v["error"]
                    .as_str()
                    .or_else(|| v["items"][0]["reason"].as_str())
                    .unwrap_or("操作未完成，请检查服务及权限")
            );
            note = if path.ends_with("/test") {
                "连接成功".into()
            } else if path.ends_with("/now") {
                format!("已上传 {} 条，收到 {} 条", v["pushed"], v["pulled"])
            } else if path.ends_with("/push-media") {
                format!(
                    "已上传 {} 项，已存在 {} 项",
                    v["uploaded"], v["already_exists"]
                )
            } else {
                "设置已更新".into()
            };
        }
        Action::Browse(page) => {
            let value = c.json(&page.url()).await?;
            return Ok(Update::Browser(page, value));
        }
        Action::Stream(title, path, video) => {
            return Ok(Update::Playing(c.stream(title, path, video).await?));
        }
        Action::Import(path, body) => {
            let data = c.request(Method::POST, &path, Some(body)).await?;
            let v: Value = serde_json::from_slice(&data)?;
            note = format!("已导入本机 · {}", str_at(&v, "title"));
        }
    }
    Ok(Update::Settings(Box::new(Snapshot::load(c).await?), note))
}

#[derive(Default)]
struct Credentials {
    url: String,
    user: String,
    password: String,
    insecure: bool,
}
impl Credentials {
    fn draw(&mut self, ui: &mut Ui<'_>) {
        ui.text_input(&mut self.url)
            .w_fill()
            .placeholder("服务地址 https://…");
        ui.text_input(&mut self.user).w_fill().placeholder("用户名");
        ui.text_input(&mut self.password)
            .w_fill()
            .password()
            .placeholder("密码，留空沿用已保存的密码");
        super::style::switch(ui, "允许不受信任的证书", &mut self.insecure);
    }
    fn payload(&self) -> Value {
        json!({"url":self.url.trim(),"username":self.user.trim(),"password":(!self.password.is_empty()).then_some(&self.password),"allow_insecure_tls":self.insecure})
    }
    fn load(v: &Value, url: &str) -> Self {
        Self {
            url: str_at(v, url).into(),
            user: str_at(v, "username").into(),
            insecure: v["allow_insecure_tls"] == true,
            password: String::new(),
        }
    }
}
#[derive(Default)]
pub struct Connections {
    state: Option<Snapshot>,
    editing: String,
    name: String,
    protocol: usize,
    repo: Credentials,
    sync: Credentials,
    enabled: bool,
    interval: u64,
    confirm: String,
    pub note: String,
    pub browser: Option<(Browse, Value)>,
    history: Vec<(Browse, Value)>,
    search: String,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Section {
    Repositories,
    Sync,
}
impl Connections {
    pub fn update(&mut self, state: Snapshot, note: String) {
        if self.state.is_none() || note == "设置已更新" {
            self.sync = Credentials::load(&state.sync, "server_url");
            self.interval = state.sync["interval_secs"]
                .as_u64()
                .unwrap_or(300)
                .clamp(30, 3600);
            self.enabled = state.sync["enabled"] == true;
            self.editing.clear();
            self.name.clear();
            self.repo = Credentials::default();
        }
        self.note = note;
        self.confirm.clear();
        self.state = Some(state);
    }
    pub fn browse(&mut self, page: Browse, items: Value) {
        if let Some(old) = self.browser.take() {
            self.history.push(old);
        } else {
            self.history.clear();
        }
        self.search = page.query.clone();
        self.browser = Some((page, items));
        self.note.clear();
    }
    pub fn ui(
        &mut self,
        ui: &mut Ui<'_>,
        local: bool,
        items: &[Item],
        section: Section,
    ) -> Option<Task> {
        let action = if self.browser.is_some() {
            self.browser_ui(ui)
        } else {
            self.settings(ui, local, items, section)
        };
        action.map(|a| Task::Host(Box::new(a)))
    }
    fn settings(
        &mut self,
        ui: &mut Ui<'_>,
        local: bool,
        items: &[Item],
        section: Section,
    ) -> Option<Action> {
        let mut task = None;
        ui.row().w_fill().items_center().children(|ui| {
            ui.text(match section {
                Section::Repositories => "已保存的媒体源",
                Section::Sync => "同步状态",
            })
            .muted();
            ui.spacer();
            if ui.button("刷新").icon(Icon::Refresh).ghost().clicked() {
                task = Some(Action::Status);
            }
        });
        if !self.note.is_empty() {
            ui.text(&self.note).w_fill();
        }
        let Some(state) = &self.state else {
            return task;
        };
        match section {
            Section::Repositories => {
                for repo in list(&state.repos, "repositories") {
                    let id = str_at(repo, "id");
                    let protocol = str_at(repo, "protocol");
                    let name = str_at(repo, "name");
                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                        if ui.button(name).w_fill().icon(Icon::FolderOpen).clicked() {
                            task = Some(Action::Browse(Browse {
                                base: format!("/_app/{protocol}/{}", encode(id)),
                                name: name.into(),
                                ..Default::default()
                            }));
                        }
                        if ui.button("编辑").ghost().clicked() {
                            self.repo = Credentials::load(repo, "url");
                            self.editing = id.to_owned();
                            self.name = name.into();
                            self.protocol = match protocol {
                                "subsonic" => 1,
                                "jellyfin" => 2,
                                _ => 0,
                            };
                        }
                        if ui
                            .button(if self.confirm == id {
                                "确认删除"
                            } else {
                                "删除"
                            })
                            .ghost()
                            .clicked()
                        {
                            if self.confirm == id {
                                task = Some(Action::Submit(
                                    Method::DELETE,
                                    format!("/_app/repositories/{}", encode(id)),
                                    Value::Null,
                                ));
                            } else {
                                self.confirm = id.into();
                            }
                        }
                    });
                }
                ui.card().w_fill().gap(10).p(16).children(|ui| {
                    ui.heading(if self.editing.is_empty() {
                        "添加媒体源"
                    } else {
                        "编辑媒体源"
                    });
                    ui.select(
                        &mut self.protocol,
                        &[(0, "OPDS"), (1, "OpenSubsonic"), (2, "Jellyfin")],
                    )
                    .w_fill();
                    ui.text_input(&mut self.name).placeholder("名称").w_fill();
                    self.repo.draw(ui);
                    ui.row().gap(6).children(|ui| {
                        let test = ui.button("测试").clicked();
                        let save = ui.button("保存").primary().clicked();
                        if test || save {
                            let mut body = self.repo.payload();
                            body["name"] = json!(self.name);
                            body["protocol"] =
                                json!(["opds", "subsonic", "jellyfin"][self.protocol]);
                            let mut method = Method::POST;
                            let mut path = "/_app/repositories".to_owned();
                            if test {
                                path.push_str("/test");
                                if !self.editing.is_empty() {
                                    body["repository_id"] = json!(self.editing);
                                }
                            } else if !self.editing.is_empty() {
                                path.push('/');
                                path.push_str(&encode(&self.editing));
                                method = Method::PUT;
                            }
                            task = Some(Action::Submit(method, path, body));
                        }
                        if !self.editing.is_empty() && ui.button("取消").ghost().clicked() {
                            self.editing.clear();
                            self.name.clear();
                            self.repo = Credentials::default();
                        }
                    });
                });
            }
            Section::Sync => {
                ui.card().w_fill().gap(10).p(16).children(|ui| {
                    ui.heading("本机与 XMedia 同步");
                    let status = &state.sync;
                    if status["configured"] == true {
                        ui.text(format!(
                            "{} · 上次上传 {} 条，收到 {} 条",
                            if status["syncing"] == true {
                                "同步中"
                            } else if status["enabled"] == true {
                                "已开启"
                            } else {
                                "已暂停"
                            },
                            status["last_pushed"],
                            status["last_pulled"]
                        ))
                        .w_fill()
                        .muted();
                    }
                    if let Some(err) = status["last_error"].as_str() {
                        ui.text(err).w_fill();
                    }
                    self.sync.draw(ui);
                    super::style::switch(ui, "自动同步", &mut self.enabled);
                    ui.text(format!("同步间隔 {} 秒", self.interval)).muted();
                    ui.slider(&mut self.interval, 30..=3600).step(30).w_fill();
                    ui.row().gap(6).children(|ui| {
                        let test = ui.button("测试").clicked();
                        let save = ui.button("保存").primary().clicked();
                        if test || save {
                            let mut body = self.sync.payload();
                            body["server_url"] = body["url"].take();
                            body["enabled"] = json!(self.enabled);
                            body["interval_secs"] = json!(self.interval);
                            task = Some(Action::Submit(
                                if test { Method::POST } else { Method::PUT },
                                if test {
                                    "/_app/sync/test"
                                } else {
                                    "/_app/sync/config"
                                }
                                .into(),
                                body,
                            ));
                        }
                        if ui
                            .button("立即同步")
                            .disabled(status["configured"] != true)
                            .clicked()
                        {
                            task = Some(Action::Submit(
                                Method::POST,
                                "/_app/sync/now".into(),
                                Value::Null,
                            ));
                        }
                    });
                    if status["configured"] == true
                        && ui
                            .button(if self.confirm == "sync" {
                                "确认清除同步设置"
                            } else {
                                "清除同步设置"
                            })
                            .ghost()
                            .clicked()
                    {
                        if self.confirm == "sync" {
                            task = Some(Action::Submit(
                                Method::DELETE,
                                "/_app/sync/config".into(),
                                Value::Null,
                            ));
                        } else {
                            self.confirm = "sync".into();
                        }
                    }
                    if local && status["can_upload_media"] == true {
                        ui.heading("上传本机作品");
                        for item in items {
                            if ui
                                .button(&item.title)
                                .icon(Icon::ArrowUp)
                                .w_fill()
                                .clicked()
                            {
                                let kind = match item.kind {
                                    Kind::Book => "book",
                                    Kind::Comic => "comic_series",
                                    Kind::Music => "music_track",
                                    Kind::Video => "video",
                                };
                                task = Some(Action::Submit(
                                    Method::POST,
                                    "/_app/sync/push-media".into(),
                                    json!({"targets":[{"kind":kind,"id":item.id}]}),
                                ));
                            }
                        }
                    }
                });
            }
        }
        task
    }
    pub fn back(&mut self) {
        self.browser = self.history.pop();
        self.search = self
            .browser
            .as_ref()
            .map(|(p, _)| p.query.clone())
            .unwrap_or_default();
    }
    fn browser_ui(&mut self, ui: &mut Ui<'_>) -> Option<Action> {
        let (page, v) = self.browser.as_ref()?;
        let base = &page.base;
        let mut task = None;
        ui.heading(&page.name).w_fill();
        if !self.note.is_empty() {
            ui.text(&self.note).w_fill();
        }
        ui.row().w_fill().gap(6).children(|ui| {
            let enter = ui
                .text_input(&mut self.search)
                .placeholder("搜索媒体源")
                .w_fill()
                .submitted();
            if ui.button("搜索").primary().clicked() || enter {
                task = Some(Action::Browse(Browse {
                    query: self.search.clone(),
                    sub: String::new(),
                    offset: 0,
                    ..page.clone()
                }));
            }
        });
        let sub = |value: &str| {
            Action::Browse(Browse {
                sub: value.into(),
                offset: 0,
                ..page.clone()
            })
        };
        for nav in list(v, "nav_links") {
            if ui
                .button(str_at(nav, "title"))
                .icon(Icon::Folder)
                .w_fill()
                .clicked()
            {
                task = Some(sub(str_at(nav, "href")));
            }
        }
        for entry in list(v, "entries") {
            ui.text(str_at(entry, "title")).font_semibold().w_fill();
            for file in list(entry, "downloads") {
                if ui
                    .button(format!("导入 {}", str_at(file, "format")))
                    .icon(Icon::Download)
                    .clicked()
                {
                    task = Some(Action::Import(
                        format!("{base}/import"),
                        json!({"url":file["href"]}),
                    ));
                }
            }
        }
        for album in list(v, "albums") {
            if ui
                .button(format!(
                    "{} · {}",
                    str_at(album, "name"),
                    str_at(album, "artist")
                ))
                .w_fill()
                .clicked()
            {
                task = Some(sub(str_at(album, "id")));
            }
        }
        for song in list(v, "songs") {
            let id = encode(str_at(song, "id"));
            let title = str_at(song, "title");
            ui.row().w_fill().gap(6).children(|ui| {
                if ui.button(title).icon(Icon::Play).w_fill().clicked() {
                    task = Some(Action::Stream(
                        title.into(),
                        format!("{base}/stream/{id}"),
                        false,
                    ));
                }
                if ui.button("导入").clicked() {
                    task = Some(Action::Import(format!("{base}/import/{id}"), json!({})));
                }
            });
        }
        for item in list(v, "items").iter().chain(list(v, "episodes")) {
            let title = str_at(item, "name");
            let id = str_at(item, "id");
            let series = item["kind"] == "series";
            if ui
                .button(title)
                .w_fill()
                .icon(if series { Icon::Folder } else { Icon::Play })
                .clicked()
            {
                task = Some(if series {
                    sub(id)
                } else {
                    Action::Stream(title.into(), format!("{base}/stream/{}", encode(id)), true)
                });
            }
        }
        for (key, label) in [("prev_url", "上一页"), ("next_url", "下一页")] {
            if let Some(url) = v[key].as_str()
                && ui.button(label).clicked()
            {
                task = Some(sub(url));
            }
        }
        if (list(v, "albums").len() == 40 || page.offset + 40 < v["total"].as_u64().unwrap_or(0))
            && ui.button("下一页").clicked()
        {
            task = Some(Action::Browse(Browse {
                offset: page.offset + 40,
                ..page.clone()
            }));
        }
        task
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn native_services_use_local_router() {
        let dir = tempfile::tempdir().unwrap();
        let c = Client::open(dir.path().to_owned()).await.unwrap();
        let state = Snapshot::load(&c).await.unwrap();
        assert_eq!(state.sync["configured"], false);
        assert!(c.json("/_app/storage").await.unwrap()["active_root"].is_string());
        for protocol in ["opds", "subsonic", "jellyfin"] {
            let update = execute(
                &c,
                Action::Submit(
                    Method::POST,
                    "/_app/repositories".into(),
                    json!({"name":"Test","protocol":protocol,"url":"https://example.com/lib"}),
                ),
            )
            .await
            .unwrap();
            let Update::Settings(state, _) = update else {
                panic!()
            };
            let row = &state.repos["repositories"][0];
            assert_eq!(row["protocol"], protocol);
            execute(
                &c,
                Action::Submit(
                    Method::DELETE,
                    format!("/_app/repositories/{}", str_at(row, "id")),
                    Value::Null,
                ),
            )
            .await
            .unwrap();
            assert!(list(&Snapshot::load(&c).await.unwrap().repos, "repositories").is_empty());
        }
    }
}
