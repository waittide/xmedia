//! Shared XMedia discussion targets. Source comments are read-only and kept separate.
use super::{
    Client, Pending, Worker,
    client::Kind,
    connections::{encode, list, str_at},
};
#[cfg(test)]
mod tests;
use axum::http::Method;
use cpui::{IconName as Icon, Ui};
use serde_json::{Value, json};

#[derive(Clone, Debug)]
pub(super) struct Target {
    pub kind: Kind,
    pub key: String,
    pub sub: String,
    pub plugin: Option<Value>,
}
impl Target {
    pub fn new(
        kind: Kind,
        id: Option<uuid::Uuid>,
        source: Option<&Value>,
        sub: String,
    ) -> Option<Self> {
        if let Some(v) = source {
            let src = str_at(v, "source_id");
            let keys: &[&str] = if kind == Kind::Book {
                &["book_url", "detail_url"]
            } else {
                &["video_id", "vod_id", "detail_url", "play_url"]
            };
            if !src.is_empty()
                && let Some(key) = keys.iter().map(|k| str_at(v, k)).find(|s| !s.is_empty())
            {
                let plugin = json!({"source_id":src,"detail_url":if kind==Kind::Book{json!(key)}else{v["detail_url"].clone()},"play_url":v["play_url"],"target_id":v["video_id"],"chapter_url":v["chapter_url"],"group_name":v["group_name"]});
                return Some(Self {
                    kind,
                    key: format!("{src}::{key}"),
                    sub,
                    plugin: Some(plugin),
                });
            }
        }
        Some(Self {
            kind,
            key: id?.to_string(),
            sub,
            plugin: None,
        })
    }
    fn scope(&self) -> &str {
        if self.plugin.is_some() {
            "online"
        } else {
            "local"
        }
    }
    pub fn payload(&self) -> Value {
        json!({"media_kind":self.kind.as_str(),"target_scope":self.scope(),"target_key":self.key,"sub_key":self.sub})
    }
    pub fn query(&self) -> String {
        format!(
            "media_kind={}&target_scope={}&target_key={}&sub_key={}",
            self.kind.as_str(),
            self.scope(),
            encode(&self.key),
            encode(&self.sub)
        )
    }
    pub async fn counts(&self, c: &Client) -> anyhow::Result<Value> {
        let mut v = c
            .json(&format!(
                "/interactions/comments/anchor-counts?{}&sub_keys={}&anchor_type=paragraph",
                self.query(),
                encode(&self.sub)
            ))
            .await?;
        Ok(v["counts_by_sub_key"][&self.sub].take())
    }
}
pub(super) async fn post(c: &Client, path: &str, data: Value) -> anyhow::Result<Value> {
    let data = c.request(Method::POST, path, Some(data)).await?;
    Ok(serde_json::from_slice(&data)?)
}
#[derive(Default)]
pub(super) struct Comments {
    target: Option<Target>,
    anchor: String,
    quote: String,
    page: u64,
    rows: Vec<Value>,
    total: u64,
    more: bool,
    plugin: bool,
    oldest: bool,
    reply: Option<(String, String)>,
    confirm: String,
    draft: String,
    error: String,
    load: Option<Pending<Value>>,
    write: Option<Pending<()>>,
    pub changed: bool,
}
impl Comments {
    pub fn open(&mut self, target: Target, anchor: String, quote: String) {
        *self = Self {
            target: Some(target),
            anchor,
            quote,
            ..Self::default()
        };
    }
    pub fn is_paragraph(&self) -> bool {
        !self.anchor.is_empty()
    }
    fn load(&mut self, ui: &Ui<'_>, worker: &Worker, page: u64) {
        let Some(t) = self.target.clone() else { return };
        let anchor = self.anchor.clone();
        let plugin = self.plugin;
        let oldest = self.oldest;
        self.error.clear();
        self.page = page;
        if page == 1 {
            self.rows.clear();
            self.more = false;
            self.total = 0;
        }
        self.load=Some(worker.background(ui.waker(),move|c|async move{
            if plugin && let Some(mut v)=t.plugin{
                v["page"]=json!(page);v["sort"]=json!(if oldest{"latest"}else{"hot"});
                let res=post(&c,&format!("/{}/online/comments",t.kind.as_str()),v).await?;
                anyhow::ensure!(res["supported"]!=false,"该在线源未提供评论");return Ok(res);
            }
            let ty=if anchor.is_empty(){"none"}else{"paragraph"};
            let sort=if oldest{"oldest"}else{"latest"};
            c.json(&format!("/interactions/comments?{}&anchor_type={ty}&anchor_value={}&page={page}&page_size=24&sort={sort}",t.query(),encode(&anchor))).await
        }));
    }
    fn submit(&mut self, ui: &Ui<'_>, worker: &Worker, delete: Option<String>) {
        let Some(target) = &self.target else { return };
        let mut body = target.payload();
        body["content"] = json!(self.draft.trim());
        body["anchor_type"] = json!(if self.anchor.is_empty() {
            "none"
        } else {
            "paragraph"
        });
        body["anchor_value"] = json!(self.anchor);
        if let Some((id, name)) = &self.reply {
            body["parent_id"] = json!(id);
            body["reply_to_user_name"] = json!(name);
        }
        self.error.clear();
        self.confirm = delete.clone().unwrap_or_default();
        self.write = Some(worker.background(ui.waker(), move |c| async move {
            if let Some(id) = delete {
                c.request(
                    Method::DELETE,
                    &format!("/interactions/comments/{}", encode(&id)),
                    None,
                )
                .await?;
            } else {
                post(&c, "/interactions/comments", body).await?;
            }
            Ok(())
        }));
    }
    pub fn show(&mut self, ui: &mut Ui<'_>, worker: &Worker) {
        if self.page == 0 {
            self.load(ui, worker, 1);
        }
        if let Some(res) = self.write.as_ref().and_then(Pending::poll) {
            self.write = None;
            match res {
                Ok(()) => {
                    if self.confirm.is_empty() {
                        self.draft.clear();
                    }
                    self.confirm.clear();
                    self.reply = None;
                    self.changed = true;
                    self.load(ui, worker, 1);
                }
                Err(e) => self.error = e.to_string(),
            }
        }
        if let Some(res) = self.load.as_ref().and_then(Pending::poll) {
            self.load = None;
            match res {
                Ok(v) => {
                    self.rows.extend_from_slice(list(&v, "items"));
                    self.more = v["has_more"] == true;
                    self.total = v["total_with_replies"]
                        .as_u64()
                        .or(v["total"].as_u64())
                        .unwrap_or(self.rows.len() as u64);
                }
                Err(e) => self.error = e.to_string(),
            }
        }
        let busy = self.write.is_some();
        if !self.quote.is_empty() {
            ui.text(&self.quote)
                .text_size(13)
                .muted()
                .w_fill()
                .truncate();
        }
        ui.row().w_fill().items_center().children(|ui| {
            if self.target.as_ref().is_some_and(|t| t.plugin.is_some()) && !self.is_paragraph() {
                let mut source = self.plugin;
                ui.segmented(&mut source)
                    .aria_label("评论来源")
                    .w_fill()
                    .children(|g| {
                        g.item(false, "站内");
                        g.item(true, "在线源");
                    });
                if source != self.plugin && !busy {
                    self.plugin = source;
                    self.oldest = false;
                    self.reply = None;
                    self.confirm.clear();
                    self.load(ui, worker, 1);
                }
            } else {
                ui.text(format!("共 {} 条", self.total)).w_fill().muted();
            }
            let label = match (self.plugin, self.oldest) {
                (true, false) => "热门",
                (false, true) => "最早",
                _ => "最新",
            };
            if ui
                .button(label)
                .icon(Icon::Sort)
                .ghost()
                .disabled(busy)
                .clicked()
            {
                self.oldest = !self.oldest;
                self.load(ui, worker, 1);
            }
            if ui
                .button("刷新评论")
                .icon_only()
                .icon(Icon::Refresh)
                .ghost()
                .disabled(busy)
                .clicked()
            {
                self.load(ui, worker, 1);
            }
        });
        if !self.error.is_empty() {
            ui.text(&self.error).w_fill().text_size(13);
        }
        if !self.plugin {
            if let Some((_, name)) = self.reply.clone() {
                ui.row().w_fill().items_center().children(|ui| {
                    ui.text(format!("回复 {name}")).w_fill().truncate();
                    if ui.button("取消回复").ghost().disabled(busy).clicked() {
                        self.reply = None;
                    }
                });
            }
            ui.row().w_fill().gap(6).items_center().children(|ui| {
                ui.text_input(&mut self.draft)
                    .placeholder("写评论…")
                    .aria_label("评论内容")
                    .w_fill()
                    .disabled(busy);
                if ui
                    .button("发表")
                    .primary()
                    .disabled(busy || self.draft.trim().is_empty())
                    .clicked()
                {
                    ui.clear_focus();
                    self.submit(ui, worker, None);
                }
            });
        }
        let mut delete = None;
        ui.scroll().fill().children(|ui| {
            ui.column().w_fill().gap(8).children(|ui| {
                if self.rows.is_empty() && self.load.is_none() && self.error.is_empty() {
                    ui.text("还没有评论").muted();
                }
                for root in &self.rows {
                    for (i, row) in std::iter::once(root)
                        .chain(list(root, "replies"))
                        .enumerate()
                    {
                        let name = if self.plugin {
                            str_at(row, "author")
                        } else {
                            str_at(row, "author_name")
                        };
                        let id = str_at(row, "id");
                        ui.column()
                            .w_fill()
                            .pl(if i > 0 { 20 } else { 0 })
                            .gap(2)
                            .children(|ui| {
                                ui.row().w_fill().items_center().children(|ui| {
                                    ui.text(name)
                                        .text_size(14)
                                        .font_medium()
                                        .w_fill()
                                        .truncate();
                                    ui.text(
                                        str_at(row, "created_at")
                                            .chars()
                                            .take(10)
                                            .collect::<String>(),
                                    )
                                    .text_size(12)
                                    .muted();
                                });
                                let to = str_at(row, "reply_to_user_name");
                                let content = str_at(row, "content");
                                ui.text(if to.is_empty() {
                                    content.to_owned()
                                } else {
                                    format!("回复 {to}　{content}")
                                })
                                .w_fill()
                                .selectable();
                                if !self.plugin {
                                    ui.row().w_fill().items_center().children(|ui| {
                                        if ui.button("回复").ghost().disabled(busy).clicked() {
                                            self.reply =
                                                Some((str_at(root, "id").into(), name.into()));
                                            self.confirm.clear();
                                        }
                                        if row["can_delete"] == true {
                                            if self.confirm == id {
                                                if ui
                                                    .button("确认删除")
                                                    .ghost()
                                                    .disabled(busy)
                                                    .clicked()
                                                {
                                                    delete = Some(id.to_owned());
                                                }
                                                if ui
                                                    .button("取消")
                                                    .ghost()
                                                    .disabled(busy)
                                                    .clicked()
                                                {
                                                    self.confirm.clear();
                                                }
                                            } else if ui
                                                .button("删除")
                                                .ghost()
                                                .disabled(busy)
                                                .clicked()
                                            {
                                                self.confirm = id.into();
                                            }
                                        }
                                    });
                                }
                            });
                    }
                    ui.separator();
                }
                if self.load.is_some() {
                    ui.spinner();
                } else if self.more && ui.button("更多评论").w_fill().clicked() {
                    self.load(ui, worker, self.page + 1);
                }
            });
        });
        if delete.is_some() {
            self.submit(ui, worker, delete);
        }
    }
}
