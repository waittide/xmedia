use super::{
    Item, Task,
    client::{Client, Kind},
    connections::{list, str_at},
};
use anyhow::Result;
use axum::http::Method;
use cpui::{IconName as Icon, Ui};
use serde_json::{Value, json};

pub enum Request {
    Open(Item),
    Edit(Item, Value),
    Search(String, String),
    Candidate(Value),
    Apply(Value),
    Delete(Item),
}
pub enum ResultView {
    Item(Box<Detail>),
    Candidates(Value),
    Preview(Value),
    Refresh,
}
fn route(item: &Item) -> String {
    let key = match item.kind {
        Kind::Book => "book/books",
        Kind::Comic => "comic/series",
        Kind::Music => "music/tracks",
        Kind::Video => "video/videos",
    };
    format!("/{key}/{}", item.id)
}
fn join(value: &Value, key: &str) -> String {
    list(value, key)
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join("，")
}
fn values(raw: &str) -> Vec<String> {
    raw.split([',', '，'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}
pub async fn execute(c: &Client, request: Request) -> Result<ResultView> {
    Ok(match request {
        Request::Open(item) => {
            let v = c.json(&route(&item)).await?;
            let (data, entity) = match item.kind {
                Kind::Book => (&v["metadata"], "book"),
                Kind::Comic => (&v["series"], "comic_series"),
                Kind::Music => (&v, "music_track"),
                Kind::Video => (
                    &v["video"],
                    if v["video"]["episode_number"].is_number() {
                        "video_episode"
                    } else {
                        "video_movie"
                    },
                ),
            };
            let mut name = str_at(data, "title").to_owned();
            if name.is_empty() {
                name = item.title.clone();
            }
            let creator = match item.kind {
                Kind::Book => join(data, "authors"),
                Kind::Comic => join(data, "writers"),
                Kind::Music => item.detail.clone(),
                Kind::Video => str_at(data, "studio").into(),
            };
            let summary = str_at(
                data,
                if item.kind == Kind::Book {
                    "description"
                } else {
                    "summary"
                },
            )
            .to_owned();
            let info = Detail {
                item,
                entity,
                title: name.clone(),
                search: name,
                creator,
                summary,
                tags: join(data, "tags"),
                editing: false,
                confirm: false,
                preview: Value::Null,
                results: Value::Null,
                missing: true,
                artwork: true,
            };
            ResultView::Item(Box::new(info))
        }
        Request::Edit(item, data) => {
            let mut url = route(&item);
            let method = if item.kind == Kind::Music {
                url.push_str("/tags");
                Method::PUT
            } else {
                Method::PATCH
            };
            c.request(method, &url, Some(data)).await?;
            ResultView::Refresh
        }
        Request::Search(url, keyword) => {
            let query = c.json(&url).await?;
            let mut body = query["query"].clone();
            body["keyword"] = json!(keyword);
            let response = c
                .request(Method::POST, "/scraper/search", Some(body))
                .await?;
            ResultView::Candidates(serde_json::from_slice(&response)?)
        }
        Request::Candidate(input) => ResultView::Preview(serde_json::from_slice(
            &c.request(Method::POST, "/scraper/detail", Some(input))
                .await?,
        )?),
        Request::Apply(input) => {
            c.request(Method::POST, "/scraper/apply", Some(input))
                .await?;
            ResultView::Refresh
        }
        Request::Delete(item) => {
            c.request(Method::DELETE, &route(&item), None).await?;
            ResultView::Refresh
        }
    })
}
pub struct Detail {
    pub item: Item,
    entity: &'static str,
    title: String,
    creator: String,
    summary: String,
    tags: String,
    search: String,
    editing: bool,
    confirm: bool,
    pub preview: Value,
    pub results: Value,
    missing: bool,
    artwork: bool,
}
impl Detail {
    fn patch(&self) -> Value {
        let tags = values(&self.tags);
        match self.item.kind {
            Kind::Book => {
                json!({"title":self.title.trim(),"description":self.summary,"authors":values(&self.creator),"tags":tags})
            }
            Kind::Comic => {
                json!({"title":self.title.trim(),"summary":self.summary,"writers":values(&self.creator),"tags":tags})
            }
            Kind::Music => json!({"tags":tags}),
            Kind::Video => {
                json!({"title":self.title.trim(),"summary":self.summary,"studio":self.creator,"tags":tags})
            }
        }
    }
    pub fn show(&mut self, ui: &mut Ui<'_>, cover: &cpui::Bitmap) -> Option<Task> {
        let mut task = None;
        let run = |action| Task::Detail(Box::new(action));
        let kind = self.item.kind;
        ui.row()
            .w_fill()
            .gap(16)
            .py(8)
            .items_center()
            .children(|ui| {
                let (w, h) = cover.size();
                let height = (104. * h as f32 / w as f32).min(152.);
                ui.column()
                    .size(104, height)
                    .rounded(4)
                    .overflow_hidden()
                    .shadow_sm()
                    .children(|ui| {
                        ui.image(cover).size(104, height);
                    });
                ui.column().gap(8).w_fill().children(|ui| {
                    ui.heading(&self.item.title).w_fill();
                    ui.text(&self.item.detail).w_fill().muted();
                    if !self.item.group.is_empty() {
                        ui.text(&self.item.group).w_fill().muted();
                    }
                });
            });
        ui.row().gap(6).children(|ui| {
            let play = matches!(kind, Kind::Music | Kind::Video);
            if ui
                .button(if play { "播放" } else { "阅读" })
                .icon(if play { Icon::Play } else { Icon::Bookmark })
                .primary()
                .clicked()
            {
                task = Some(Task::Open(self.item.clone()));
            }
            if ui
                .button(if self.editing {
                    "取消编辑"
                } else {
                    "编辑"
                })
                .clicked()
            {
                self.editing = !self.editing;
            }
            if self.item.online && ui.button("缓存").clicked() {
                task = Some(Task::Online(
                    kind,
                    Box::new(super::explore::Action::Cache(self.item.id.to_string())),
                ));
            }
        });
        if self.editing {
            if kind != Kind::Music {
                ui.text_input(&mut self.title).placeholder("标题").w_fill();
                ui.text_input(&mut self.creator)
                    .placeholder(if kind == Kind::Video {
                        "制片公司"
                    } else {
                        "作者，逗号分隔"
                    })
                    .w_fill();
                ui.textarea(&mut self.summary)
                    .multiline(5)
                    .placeholder("简介")
                    .w_fill();
            }
            ui.text_input(&mut self.tags)
                .placeholder("标签，逗号分隔")
                .w_fill();
            if ui
                .button("保存修改")
                .primary()
                .disabled(self.title.trim().is_empty())
                .clicked()
            {
                task = Some(run(Request::Edit(self.item.clone(), self.patch())));
            }
        } else {
            if !self.summary.is_empty() {
                ui.text(&self.summary).w_fill().selectable();
            }
            if !self.tags.is_empty() {
                ui.text(&self.tags).w_fill().muted();
            }
        }
        ui.heading("元数据刮削");
        ui.row().w_fill().gap(8).children(|ui| {
            ui.text_input(&mut self.search).w_fill();
            if ui
                .button("搜索")
                .disabled(self.search.trim().is_empty())
                .clicked()
            {
                let url = format!(
                    "/scraper/entity-query?entity_kind={}&entity_id={}",
                    self.entity, self.item.id
                );
                task = Some(run(Request::Search(url, self.search.clone())));
            }
        });
        if let Some(rows) = self.results.as_array() {
            if rows.is_empty() {
                ui.text("没有匹配的元数据").muted();
            }
            for candidate in rows {
                if ui
                    .button(format_args!(
                        "{} · {}",
                        str_at(candidate, "title"),
                        str_at(candidate, "provider_name")
                    ))
                    .w_fill()
                    .clicked()
                {
                    task = Some(run(Request::Candidate(candidate.clone())));
                }
            }
        }
        if self.preview.is_object() {
            ui.card().gap(8).w_fill().children(|ui|{
                ui.heading("应用前预览");for key in ["title","summary","year","publisher_or_studio"]{let value=&self.preview[key];if !value.is_null(){ui.text(value.as_str().map(str::to_owned).unwrap_or_else(||value.to_string())).w_fill();}}
                super::style::switch(ui,"仅补充缺失字段",&mut self.missing);super::style::switch(ui,"更新封面",&mut self.artwork);
                if ui.button("应用元数据").primary().clicked(){task=Some(run(Request::Apply(json!({"entity_kind":self.entity,"entity_id":self.item.id,"metadata":self.preview,"only_fill_missing":self.missing,"apply_cover":self.artwork,"write_sidecar":false}))));}
            });
        }
        if self.confirm {
            ui.text("确认删除这部作品？托管的媒体文件及关联记录可能一并删除。")
                .w_fill();
            ui.row().gap(8).children(|ui| {
                if ui.button("确认删除").danger().clicked() {
                    task = Some(run(Request::Delete(self.item.clone())));
                }
                if ui.button("取消").clicked() {
                    self.confirm = false;
                }
            });
        } else if ui.button("删除作品").ghost().clicked() {
            self.confirm = true;
        }
        task
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn update_imported_book() {
        let dir = tempfile::tempdir().unwrap();
        let c = Client::open(dir.path().join("db")).await.unwrap();
        let path = dir.path().join("Novella.txt");
        std::fs::write(&path, "山海之间").unwrap();
        c.import(&path).await.unwrap();
        let item = c.list(Kind::Book).await.unwrap().remove(0);
        let ResultView::Item(mut view) = execute(&c, Request::Open(item.clone())).await.unwrap()
        else {
            panic!()
        };
        view.title = "星光".into();
        view.creator = "甲，乙".into();
        view.tags = "夜晚, 旅行".into();
        execute(&c, Request::Edit(item.clone(), view.patch()))
            .await
            .unwrap();
        let new = c.json(&route(&item)).await.unwrap();
        assert_eq!(new["metadata"]["title"], "星光");
        assert_eq!(new["metadata"]["authors"], json!(["甲", "乙"]));
    }
}
