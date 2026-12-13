//! Source plugins run in the same domain services used by the Web client.
use super::{
    Task, Update,
    client::{Client, Kind},
    connections::{list, str_at},
    document,
};
use anyhow::{Context, Result, ensure};
use axum::http::Method;
use cpui::{Bitmap, IconName as Icon, Ui};
use serde_json::{Value, json};

mod auth;
mod browse;
mod manager;
pub(super) mod market;
mod order;
use super::{Pending, Worker};

pub enum Action {
    Reorder(Vec<String>),
    Stores(Option<Vec<String>>),
    Sources,
    Plugin(Method, String, Value),
    Query(String, Value),
    Detail(Value),
    Read(Value, usize, usize),
    Play(String, Value),
    Track(Value),
    Cache(String),
}
pub enum View {
    Reordered(Vec<String>),
    Stores(Vec<String>),
    Sources(Value, String),
    Results(String, Value, Value),
    Detail(Value),
    Chapter(Value, usize, usize, Option<Bitmap>),
}
async fn post(c: &Client, path: &str, data: Value) -> Result<Value> {
    let bytes = c.request(Method::POST, path, Some(data)).await?;
    if bytes.is_empty() {
        return Ok(Value::Null);
    }
    Ok(serde_json::from_slice(&bytes)?)
}
pub(super) fn proxy(value: &Value, kind: Kind) -> Result<String> {
    let url = value.as_str().context("媒体源没有返回代理地址")?;
    let path = url.strip_prefix("/api/v1").unwrap_or(url);
    ensure!(
        path.starts_with(&format!("/{}/online/", kind.as_str())) && !path.contains(".."),
        "无效的代理地址"
    );
    Ok(path.into())
}
pub(super) fn music_cover_id(item: &Value) -> Option<String> {
    use super::connections::encode;
    let source = str_at(item, "source_id");
    let cover = str_at(item, "cover_id");
    let track = str_at(item, "track_id");
    if source.is_empty() || cover.is_empty() && track.is_empty() {
        return None;
    }
    Some(format!(
        "/music/online/cover-proxy?source_id={}&cover_id={}&track_id={}",
        encode(source),
        encode(cover),
        encode(track)
    ))
}
fn title(item: &Value) -> &str {
    item["title"]
        .as_str()
        .or_else(|| item["name"].as_str())
        .unwrap_or("未命名")
}
fn normalize(k: Kind, entry: &Value, parent: &Value) -> Value {
    let mut item = if k == Kind::Book && entry["book"].is_object() {
        entry["book"].clone()
    } else {
        entry.clone()
    };
    if !item.is_object() {
        return Value::Null;
    }
    for key in ["source_id", "source_name"] {
        item[key] = if entry[key].is_string() {
            entry[key].clone()
        } else {
            parent[key].clone()
        };
    }
    if k == Kind::Video {
        item["video_id"] = item["vod_id"].clone();
    }
    item
}
pub async fn execute(c: &Client, k: Kind, action: Action) -> Result<Update> {
    let domain = k.as_str();
    let base = format!("/{domain}/online");
    let plugins = format!("/plugins?domain={domain}");
    let view = match action {
        Action::Reorder(ids) => {
            let response = post(
                c,
                &format!("/plugins/reorder?domain={domain}"),
                json!({"domain":domain,"ordered_ids":ids}),
            )
            .await?;
            let rows = response.as_array().context("插件排序返回无效")?;
            View::Reordered(rows.iter().map(|s| str_at(s, "id").to_owned()).collect())
        }
        Action::Sources => View::Sources(c.json(&plugins).await?, String::new()),
        Action::Plugin(method, path, body) => {
            let data = c.request(method, &path, Some(body)).await?;
            let report: Value = serde_json::from_slice(&data).unwrap_or_default();
            let note = if let Some(err) = list(&report, "errors").first() {
                err.to_string()
            } else {
                match (
                    report["imported_count"].as_u64(),
                    report["updated_count"].as_u64(),
                ) {
                    (Some(n), Some(m)) => format!("已安装 {n} 个，更新 {m} 个"),
                    _ => "插件已更新".into(),
                }
            };
            View::Sources(c.json(&plugins).await?, note)
        }
        Action::Stores(change) => {
            let bytes = if let Some(repos) = change {
                c.request(Method::PUT, "/plugins/repos", Some(json!({"repos":repos})))
                    .await?
            } else {
                c.get("/plugins/repos").await?
            };
            let mut v: Value = serde_json::from_slice(&bytes)?;
            View::Stores(serde_json::from_value(v["repos"].take())?)
        }
        Action::Query(endpoint, payload) => {
            let v = post(c, &format!("{base}/{endpoint}"), payload.clone()).await?;
            View::Results(endpoint, payload, v)
        }
        Action::Detail(item) => {
            let source = &item["source_id"];
            let mut detail = match k {
                Kind::Book => {
                    let response = post(c, &format!("{base}/book-info"), item.clone()).await?;
                    let mut v = response["detail"].clone();
                    let toc = post(
                        c,
                        &format!("{base}/toc"),
                        json!({"source_id":source,"toc_url":v["toc_url"],"book":v}),
                    )
                    .await?;
                    v["chapters"] = toc["chapters"].clone();
                    v
                }
                Kind::Comic => {
                    let response = post(c, &format!("{base}/detail"), item.clone()).await?;
                    let mut v = response["detail"].clone();
                    v["chapters"] = response["chapters"].clone();
                    if list(&v, "chapters").is_empty() {
                        v["chapters"] = post(
                            c,
                            &format!("{base}/chapters"),
                            json!({"source_id":source,"toc_url":v["toc_url"],"comic":v}),
                        )
                        .await?["chapters"]
                            .take();
                    }
                    v
                }
                Kind::Video => post(c, &format!("{base}/detail"), item.clone()).await?,
                Kind::Music if item["item_type"] == "playlist" => {
                    let mut value = item.clone();
                    let page = item["playlist_page"].as_u64().unwrap_or(1);
                    let mut response=post(c,&format!("{base}/explore"),json!({"source_id":source,"explore_url":item["track_id"],"page":page,"limit":50})).await?;
                    value["tracks"] = response["results"].take();
                    value["playlist_page"] = json!(page);
                    value
                }
                Kind::Music => item.clone(),
            };
            ensure!(detail.is_object(), "没有作品详情");
            for (key, value) in item.as_object().context("无效的搜索结果")? {
                if detail[key].is_null() {
                    detail[key] = value.clone();
                }
            }
            View::Detail(detail)
        }
        Action::Read(mut data, index, page) => {
            let image = if k == Kind::Comic {
                if data["pages"].is_null() {
                    data = post(c, &format!("{base}/pages"), data).await?;
                }
                let url = proxy(&data["pages"][page]["proxy_url"], k)?;
                Some(document::decode(c.get(&url).await?)?)
            } else {
                data = post(c, &format!("{base}/content"), data).await?;
                None
            };
            View::Chapter(data, index, page, image)
        }
        Action::Play(name, request) => {
            let endpoint = if k == Kind::Video { "play" } else { "stream" };
            let result = post(c, &format!("{base}/{endpoint}"), request.clone()).await?;
            let path = proxy(&result["proxy_stream_url"], k)?;
            let mut player = c.stream(name, path, k == Kind::Video).await?;
            player.metadata.artist = str_at(&request, "artist").into();
            player.metadata.cover = browse::cover_path(k, &request)
                .or_else(|| browse::cover_path(k, &result))
                .or_else(|| {
                    if k == Kind::Music {
                        music_cover_id(&request)
                    } else {
                        None
                    }
                });
            player.metadata.source = Some(request);
            return Ok(Update::Playing(player));
        }
        Action::Track(mut v) => {
            v.as_object_mut()
                .context("没有作品数据")?
                .remove("chapters");
            post(c, &format!("{base}/track"), v).await?;
            return Ok(Update::Tracked);
        }
        Action::Cache(id) => {
            let path = match k {
                Kind::Book => format!("/book/books/{id}/online/sync-epub"),
                Kind::Comic => format!("/comic/series/{id}/online/cache"),
                Kind::Video => format!("/video/videos/{id}/online/cache"),
                Kind::Music => format!("/music/tracks/{id}/online/cache"),
            };
            c.request(Method::POST, &path, Some(json!({}))).await?;
            return Ok(Update::Tracked);
        }
    };
    Ok(Update::Online(k, Box::new(view)))
}

// A result belongs only to the view which asked for it. Navigation and a
// newer search also stop awaiting the previous network request.
struct Browse {
    task: Pending<Update>,
    abort: futures_util::future::AbortHandle,
}
impl Drop for Browse {
    fn drop(&mut self) {
        self.abort.abort();
    }
}
#[derive(Default)]
pub struct Explore {
    pub active: bool,
    sources: Value,
    source: String,
    query: String,
    manager: manager::Manager,
    from_manager: bool,
    search_open: bool,
    chapter_query: String,
    chapter_reverse: bool,
    description_open: bool,
    filters: Value,
    filters_open: bool,
    header_action: Option<Action>,
    pub(super) manage: bool,
    pub note: String,
    stack: Vec<View>,
    pending: Option<Browse>,
}
impl Explore {
    pub(super) fn search(&mut self, kind: Kind, query: String) -> Option<Task> {
        self.query = query;
        if !self
            .sources
            .as_array()?
            .iter()
            .any(|s| s["enabled"] == true)
        {
            return None;
        }
        Some(Task::Online(
            kind,
            Box::new(Action::Query(
                "search".into(),
                json!({"keyword":self.query,"source_ids":null,"page":1}),
            )),
        ))
    }
    pub fn nested(&self) -> bool {
        self.manage || !self.stack.is_empty() || !self.source.is_empty()
    }
    pub fn back(&mut self) {
        self.pending = None;
        self.note.clear();
        if self.manager.account_from_discover() {
            self.management_back();
            self.manage = false;
            return;
        }
        if self.plugin_open()
            && (self.stack.is_empty() || matches!(self.stack.as_slice(), [View::Results(..)]))
        {
            self.stack.clear();
            self.source.clear();
            self.query.clear();
            self.search_open = false;
            self.header_action = None;
            self.manage = std::mem::take(&mut self.from_manager);
            return;
        }
        if self.stack.pop().is_none() {
            if self.manage {
                if !self.management_back() {
                    self.manage = false;
                }
            } else {
                self.active = false;
            }
        }
    }
    pub fn depth(&self) -> usize {
        self.stack.len()
    }
    pub(super) fn take_chapter(&mut self) -> Option<(View, &Value)> {
        if !matches!(self.stack.last(), Some(View::Chapter(..))) {
            return None;
        }
        let view = self.stack.pop()?;
        let View::Detail(detail) = self.stack.last()? else {
            return None;
        };
        Some((view, detail))
    }
    pub fn apply(&mut self, view: View) {
        self.active = true;
        self.note.clear();
        match view {
            View::Reordered(ids) => order::apply(&mut self.sources, &ids),
            View::Stores(repos) => self.manager.set_stores(repos),
            View::Sources(v, note) => {
                self.sources = v;
                self.note = note;
                self.manager.changed();
                self.stack.clear();
                self.source.clear();
            }
            v => {
                if matches!(
                    (&v, self.stack.last()),
                    (View::Chapter(..), Some(View::Chapter(..)))
                        | (View::Results(..), Some(View::Results(..)))
                ) {
                    self.stack.pop();
                }
                if let (View::Detail(new), Some(View::Detail(old))) = (&v, self.stack.last())
                    && new["item_type"] == "playlist"
                    && old["track_id"] == new["track_id"]
                {
                    self.stack.pop();
                }
                if matches!(v, View::Detail(_)) {
                    self.chapter_query.clear();
                    self.chapter_reverse = false;
                    self.description_open = false;
                }
                self.stack.push(v);
            }
        }
    }
    fn merge_source(&mut self, source: Value) {
        if let Some(rows) = self.sources.as_array_mut() {
            if let Some(row) = rows.iter_mut().find(|row| row["id"] == source["id"]) {
                *row = source;
            } else {
                rows.push(source);
            }
        }
    }
    pub(super) fn request(
        &mut self,
        ui: &Ui<'_>,
        worker: &Worker,
        k: Kind,
        mut action: Action,
        market: &market::Market,
    ) {
        if let Action::Query(endpoint, body) = &mut action
            && endpoint == "search"
            && self.filters.as_object().is_some_and(|m| !m.is_empty())
        {
            body["filters"] = self.filters.clone();
        }
        // Only the initial plugin homepage is reused. Searches and pagination
        // always use the parameters of the user's latest interaction.
        if self.stack.is_empty()
            && let Action::Query(endpoint, payload) = &action
            && endpoint == "home"
            && let Some(data) = market
                .homes
                .get(&(k, str_at(payload, "source_id").to_owned()))
        {
            self.pending = None;
            self.apply(View::Results(
                endpoint.clone(),
                payload.clone(),
                data.data.clone(),
            ));
            return;
        }
        self.note.clear();
        let (abort, registration) = futures_util::future::AbortHandle::new_pair();
        let task = worker.background(ui.waker(), move |client| async move {
            let work =
                futures_util::future::Abortable::new(execute(&client, k, action), registration);
            tokio::time::timeout(std::time::Duration::from_secs(75), work)
                .await
                .context("插件响应超时，请重试")?
                .context("已取消")?
        });
        self.pending = Some(Browse { task, abort });
    }
    pub(super) fn leave_plugin(&mut self) -> bool {
        if self.nested() || (self.source.is_empty() && !self.processing()) {
            return false;
        }
        self.cancel();
        self.source.clear();
        self.note.clear();
        true
    }
    pub(super) fn processing(&self) -> bool {
        self.pending.is_some()
    }
    pub(super) fn cancel(&mut self) {
        self.pending = None;
    }
    pub(super) fn poll(
        &mut self,
        ui: &mut Ui<'_>,
        market: &mut market::Market,
        k: Kind,
    ) -> Option<crate::mpv::Player> {
        if let Some(source) = self.manager.account.poll() {
            let id = str_at(&source, "id").to_owned();
            if self.manager.account.invalidates_home() {
                market.homes.remove(&(k, id.clone()));
            }
            if let Some(logged) = self.manager.account.logged_in() {
                if logged {
                    market.signed_in.insert(id);
                } else {
                    market.signed_in.remove(&id);
                }
            }
            self.merge_source(source);
        }
        if let Some(result) = self
            .pending
            .as_ref()
            .and_then(|request| request.task.poll())
        {
            self.pending = None;
            match result {
                Ok(Update::Online(_, v)) => {
                    if let View::Results(endpoint, _, data) = &*v
                        && endpoint == "home"
                        && !list(data, "errors").is_empty()
                        && !self.stack.is_empty()
                    {
                        ui.toast("首页刷新失败，已保留当前内容").danger();
                        return None;
                    }
                    if let View::Results(endpoint, payload, data) = &*v
                        && endpoint == "home"
                        && list(data, "errors").is_empty()
                        && data.is_object()
                    {
                        if market.homes.len() >= 12 {
                            market.homes.clear();
                        }
                        let id = str_at(payload, "source_id");
                        let name = self
                            .sources
                            .as_array()
                            .into_iter()
                            .flatten()
                            .find(|s| s["id"] == id)
                            .map(title)
                            .unwrap_or("插件首页");
                        let size = serde_json::to_vec(data).map_or(0, |bytes| bytes.len() as u64);
                        if size <= 2 * 1024 * 1024 {
                            market.homes.insert(
                                (k, id.to_owned()),
                                market::Home {
                                    title: name.into(),
                                    data: data.clone(),
                                    size,
                                },
                            );
                        }
                    }
                    self.apply(*v);
                }
                Ok(Update::Playing(player)) => return Some(player),
                Ok(_) => (),
                Err(e) => {
                    ui.toast(e.to_string()).danger();
                }
            }
        }
        None
    }
    pub fn show(
        &mut self,
        ui: &mut Ui<'_>,
        k: Kind,
        width: f32,
        busy: bool,
        market: &mut market::Market,
        worker: &Worker,
    ) -> Option<Task> {
        if self.processing() && !self.plugin_open() {
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.spinner();
                ui.text("加载中").muted().w_fill();
                if ui.button("取消").ghost().clicked() {
                    self.cancel();
                }
            });
        }
        let mut action = self.header_action.take();
        if self.manage {
            if !self.note.is_empty() {
                ui.toast(std::mem::take(&mut self.note));
            }
            if let Some(action) = ui
                .column()
                .w_fill()
                .gap(12)
                .disabled(busy)
                .children(|ui| self.manager.show(ui, k, &self.sources, market, worker))
            {
                self.manager.submit(ui, market, worker, k, action);
            }
            if let Some(id) = self.manager.enter.take() {
                return self.enter_plugin(id, k, true);
            }
            return None;
        }
        if !self.note.is_empty() {
            ui.text(&self.note).w_fill();
        }
        if self.plugin_open()
            && (self.stack.is_empty() || matches!(self.stack.last(), Some(View::Results(..))))
            && let Some(next) = self.plugin_tools(ui, k)
        {
            action = Some(next);
        }
        let mut read = None;
        match self.stack.last() {
            None | Some(View::Sources(..)) if self.source.is_empty() => {
                return self.hub(ui, k, busy);
            }
            None | Some(View::Sources(..)) => {
                if self.processing() {
                    ui.column().w_fill().items_center().pt(48).children(|ui| {
                        ui.text("正在加载插件内容…").muted().text_size(14);
                    });
                } else if !self.search_open {
                    ui.text("选择分类或搜索作品").muted();
                }
            }
            Some(View::Stores(_) | View::Reordered(_)) => {
                unreachable!("management views never enter navigation history")
            }
            Some(View::Results(endpoint, payload, data)) => {
                let mut display = browse::Display::new(
                    ui,
                    k,
                    width,
                    &mut market.covers,
                    worker,
                    self.source_row(),
                );
                if let Some(next) = display.results(endpoint, payload, data) {
                    action = Some(next);
                }
            }
            Some(View::Detail(v)) => {
                let mut display =
                    browse::Display::new(ui, k, width, &mut market.covers, worker, None);
                display.summary(v, &mut self.description_open);
                if v["item_type"] == "playlist" && k == Kind::Music {
                    if let Some(next) = display.playlist(v) {
                        action = Some(next);
                    }
                    return action.map(|a| Task::Online(k, Box::new(a)));
                }
                let chapters = list(v, "chapters");
                ui.row().w_fill().gap(10).children(|ui| {
                    if let Some(i) = chapters.iter().position(|ch| ch["is_volume"] != true)
                        && ui
                            .button("开始阅读")
                            .icon(Icon::Bookmark)
                            .w_fill()
                            .primary()
                            .clicked()
                    {
                        read = Some(i);
                    }
                    if k == Kind::Music
                        && ui
                            .button("播放")
                            .icon(Icon::Play)
                            .primary()
                            .w_fill()
                            .clicked()
                    {
                        action = Some(Action::Play(title(v).into(), v.clone()));
                    }
                    if ui.button("加入媒体库").icon(Icon::Plus).w_fill().clicked() {
                        action = Some(Action::Track(v.clone()));
                    }
                });
                if !chapters.is_empty()
                    && let Some(i) = browse::chapters(
                        ui,
                        chapters,
                        &mut self.chapter_query,
                        &mut self.chapter_reverse,
                    )
                {
                    read = Some(i);
                }
                for group in list(v, "play_groups") {
                    ui.heading(title(group));
                    for ep in list(group, "episodes") {
                        if ui.button(title(ep)).icon(Icon::Play).w_fill().clicked() {
                            action = Some(Action::Play(
                                title(ep).into(),
                                json!({"source_id":v["source_id"],"play_url":ep["play_url"],"group_name":group["name"],"video_id":v["video_id"],"detail_url":v["detail_url"]}),
                            ));
                        }
                    }
                }
            }
            Some(View::Chapter(..)) => (),
        }
        if let Some(i) = read
            && let Some(View::Detail(d)) = self
                .stack
                .iter()
                .rev()
                .find(|v| matches!(v, View::Detail(_)))
            && let Some(ch) = list(d, "chapters").get(i)
        {
            let mut ctx = d.clone();
            ctx.as_object_mut()?.remove("chapters");
            action = Some(Action::Read(
                json!({"source_id":d["source_id"],"chapter_url":ch["url"],"chapter":ch,"book":ctx,"comic":ctx,"comic_url":d["comic_url"]}),
                i,
                0,
            ));
        }
        action.map(|a| Task::Online(k, Box::new(a)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn reorder_is_persisted_for_all_installed_sources() {
        let dir = tempfile::tempdir().unwrap();
        let c = Client::open(dir.path().to_owned()).await.unwrap();
        for name in ["Alpha", "Beta", "Gamma"] {
            let script=r#"export default definePlugin({id:'book-NAME',name:'NAME',version:'1.0.0',domain:'book',baseUrl:'https://NAME.example.org',
                async search(){return []},async getBookInfo(){return {}},async getToc(){return []},async getChapterContent(){return 'text'}
            });"#.replace("NAME",name);
            post(
                &c,
                "/plugins/import?domain=book",
                json!({"domain":"book","content":script}),
            )
            .await
            .unwrap();
        }
        let loaded = c.json("/plugins?domain=book").await.unwrap();
        let mut ids = loaded
            .as_array()
            .unwrap()
            .iter()
            .map(|s| str_at(s, "id").to_owned())
            .collect::<Vec<_>>();
        assert_eq!(ids.len(), 3);
        ids.reverse();
        let Update::Online(_, response) = execute(&c, Kind::Book, Action::Reorder(ids.clone()))
            .await
            .unwrap()
        else {
            panic!()
        };
        assert!(matches!(*response,View::Reordered(saved) if saved==ids));
        let rows = c.json("/plugins?domain=book").await.unwrap();
        assert_eq!(
            rows.as_array()
                .unwrap()
                .iter()
                .map(|s| str_at(s, "id"))
                .collect::<Vec<_>>(),
            ids
        );
        assert_eq!(c.json("/plugins?domain=music").await.unwrap(), json!([]));
    }
    #[test]
    fn leaving_plugin_from_management_restores_manager() {
        let mut view = Explore::default();
        view.apply(View::Sources(
            json!([{"id":"p","enabled":true,"has_home":true}]),
            String::new(),
        ));
        view.manage = true;
        assert!(view.enter_plugin("p".into(), Kind::Book, true).is_some());
        assert!(view.plugin_open());
        view.apply(View::Results("home".into(), json!({}), json!({})));
        view.apply(View::Detail(json!({"name":"Demo"})));
        view.back();
        assert_eq!(view.depth(), 1);
        view.back();
        assert!(view.manage && !view.plugin_open());
        assert_eq!(view.depth(), 0);
    }
    #[tokio::test]
    async fn stores_persist_across_types_and_support_empty_list() {
        let dir = tempfile::tempdir().unwrap();
        let c = Client::open(dir.path().to_owned()).await.unwrap();
        let repos = vec!["https://example.com/demo.json".to_owned()];
        for (k, change, expected) in [
            (Kind::Book, Some(repos.clone()), repos.clone()),
            (Kind::Music, None, repos),
            (Kind::Music, Some(vec![]), vec![]),
            (Kind::Book, None, vec![]),
        ] {
            let Update::Online(kind, view) = execute(&c, k, Action::Stores(change)).await.unwrap()
            else {
                panic!()
            };
            assert_eq!(kind, k);
            let View::Stores(saved) = *view else { panic!() };
            assert_eq!(saved, expected);
        }
    }
    #[tokio::test]
    async fn read_through_an_imported_book_source() {
        let dir = tempfile::tempdir().unwrap();
        let c = Client::open(dir.path().to_owned()).await.unwrap();
        let code = r#"export default definePlugin({
            id: 'native-demo', name:'Demo',version:'1.0.0',domain:'book',baseUrl:'https://example.com',
            async search(){return [{name:'Test',author:'A',bookUrl:'https://example.com/book'}]},
            async getBookInfo(){return {name:'Test',bookUrl:'https://example.com/book',tocUrl:'https://example.com/toc'}},
            async getToc(){return [{title:'First',url:'https://example.com/1'}]},
            async getChapterContent(){return 'Native chapter'}
        });"#;
        let result = execute(
            &c,
            Kind::Book,
            Action::Plugin(
                Method::POST,
                "/plugins/import?domain=book".into(),
                json!({"domain":"book","content":code}),
            ),
        )
        .await
        .unwrap();
        let Update::Online(_, sources) = result else {
            panic!()
        };
        let View::Sources(listing, note) = *sources else {
            panic!()
        };
        assert_eq!(listing.as_array().unwrap().len(), 1, "{note}");
        let search = post(&c, "/book/online/search", json!({"keyword":"Test"}))
            .await
            .unwrap();
        let item = normalize(Kind::Book, &search["items"][0], &search);
        assert_eq!(item["name"], "Test", "{search}");
        let Update::Online(_, view) = execute(&c, Kind::Book, Action::Detail(item)).await.unwrap()
        else {
            panic!()
        };
        let View::Detail(detail) = *view else {
            panic!()
        };
        let ch = &detail["chapters"][0];
        let read = Action::Read(
            json!({"source_id":detail["source_id"],"chapter_url":ch["url"],"chapter":ch,"book":detail}),
            0,
            0,
        );
        let Update::Online(_, view) = execute(&c, Kind::Book, read).await.unwrap() else {
            panic!()
        };
        assert!(
            matches!(&*view,View::Chapter(v,_,_,_) if str_at(&v["content"],"content").contains("Native chapter"))
        );
        let mut reader = super::super::reading::Reader::from_plugin(Kind::Book, detail).unwrap();
        reader.plugin_page(*view).unwrap();
        assert!(
            matches!(reader.page.as_ref(),Some(super::super::Page::Text(s)) if s.contains("Native chapter"))
        );
        assert_eq!(
            reader.item.tracking.as_ref().unwrap()["book_url"],
            "https://example.com/book"
        );
        assert_eq!(
            reader.item.tracking.as_ref().unwrap()["chapter_url"],
            "https://example.com/1"
        );
    }
}
