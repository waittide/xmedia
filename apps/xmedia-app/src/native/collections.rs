use super::{
    Item, Task, Update,
    client::{Client, Kind},
    connections::{encode, list, str_at},
};
use anyhow::{Context, Result, ensure};
use axum::http::Method;
use cpui::Ui;
use serde_json::{Value, json};
use uuid::Uuid;

#[derive(Clone, Default)]
pub struct Shelf {
    id: String,
    name: String,
    description: String,
    ids: Vec<Uuid>,
    original: Vec<Uuid>,
}
pub enum Action {
    List,
    Open(Shelf),
    Save(Shelf),
    Delete(String),
}
pub enum Response {
    List(Vec<Shelf>),
    Edit(Shelf),
}
fn route(kind: Kind) -> String {
    if kind == Kind::Music {
        "/music/playlists".into()
    } else {
        format!("/{}/shelves", kind.as_str())
    }
}
fn extract_ids(rows: &[Value]) -> Vec<Uuid> {
    rows.iter()
        .filter_map(|i| i.as_str().or_else(|| i["id"].as_str())?.parse().ok())
        .collect()
}
async fn shelves(c: &Client, k: Kind) -> Result<Vec<Shelf>> {
    let data = c.json(&route(k)).await?;
    let mut out = vec![];
    for row in data.as_array().context("无法读取收藏夹")? {
        let v = if k == Kind::Comic { &row["shelf"] } else { row };
        let ids = extract_ids(list(
            row,
            if k == Kind::Comic {
                "series"
            } else {
                "book_ids"
            },
        ));
        out.push(Shelf {
            id: str_at(v, "id").into(),
            name: str_at(v, "name").into(),
            description: str_at(
                v,
                if k == Kind::Music {
                    "comment"
                } else {
                    "description"
                },
            )
            .into(),
            original: ids.clone(),
            ids,
        });
    }
    Ok(out)
}
pub async fn execute(c: &Client, k: Kind, action: Action) -> Result<Update> {
    let path = route(k);
    match action {
        Action::List => (),
        Action::Open(mut shelf) => {
            if !shelf.id.is_empty() && matches!(k, Kind::Music | Kind::Video) {
                let v = c.json(&format!("{}/{}", path, encode(&shelf.id))).await?;
                shelf.ids =
                    extract_ids(list(&v, if k == Kind::Music { "tracks" } else { "videos" }));
                shelf.original = shelf.ids.clone();
            }
            return Ok(Update::Collection(k, Response::Edit(shelf)));
        }
        Action::Delete(id) => {
            c.request(Method::DELETE, &format!("{}/{}", path, encode(&id)), None)
                .await?;
        }
        Action::Save(s) => {
            ensure!(!s.name.trim().is_empty(), "请填写名称");
            let new = s.id.is_empty();
            let mut url = path.clone();
            if !new {
                url.push('/');
                url.push_str(&encode(&s.id));
            }
            let method = if new {
                Method::POST
            } else if matches!(k, Kind::Book | Kind::Music) {
                Method::PATCH
            } else {
                Method::PUT
            };
            let mut body = json!({"name":s.name.trim()});
            match k {
                Kind::Book => (),
                Kind::Music => {
                    body["comment"] = json!(s.description);
                    body[if new {
                        "track_ids"
                    } else {
                        "replace_track_ids"
                    }] = json!(s.ids);
                }
                Kind::Comic | Kind::Video => {
                    body["description"] = json!(s.description);
                    body[if k == Kind::Comic {
                        "series_ids"
                    } else {
                        "video_ids"
                    }] = json!(s.ids);
                }
            }
            let result = c.request(method, &url, Some(body)).await?;
            if k == Kind::Book {
                if new {
                    let v: Value = serde_json::from_slice(&result)?;
                    url = format!(
                        "{}/{}",
                        path,
                        encode(v["id"].as_str().context("缺少书架 ID")?)
                    );
                }
                for id in s.ids.iter().filter(|id| !s.original.contains(id)) {
                    c.request(Method::POST, &format!("{url}/books/{id}"), None)
                        .await?;
                }
                for id in s.original.iter().filter(|id| !s.ids.contains(id)) {
                    c.request(Method::DELETE, &format!("{url}/books/{id}"), None)
                        .await?;
                }
            }
        }
    }
    Ok(Update::Collection(k, Response::List(shelves(c, k).await?)))
}
#[derive(Default)]
pub struct Collections {
    pub active: bool,
    rows: Vec<Shelf>,
    editor: Option<Shelf>,
    confirm: String,
    search: String,
}
impl Collections {
    pub fn begin_group(&mut self, ids: Vec<Uuid>) {
        self.apply(Response::Edit(Shelf {
            ids,
            ..Default::default()
        }));
    }
    pub fn apply(&mut self, response: Response) {
        self.active = true;
        self.confirm.clear();
        self.search.clear();
        match response {
            Response::List(rows) => {
                self.editor = None;
                self.rows = rows;
            }
            Response::Edit(shelf) => self.editor = Some(shelf),
        }
    }
    pub fn back(&mut self) {
        if self.editor.take().is_none() {
            self.active = false;
        }
    }
    pub fn show(
        &mut self,
        ui: &mut Ui<'_>,
        k: Kind,
        items: &[Item],
        queue: &mut Vec<Item>,
    ) -> Option<Task> {
        let run = |a| Task::Collection(k, a);
        let mut task = None;
        if let Some(s) = &mut self.editor {
            ui.text_input(&mut s.name).placeholder("名称").w_fill();
            if k != Kind::Book {
                ui.text_input(&mut s.description)
                    .placeholder("简介")
                    .w_fill();
            }
            ui.row().w_fill().gap(6).children(|ui| {
                if ui.button("保存").primary().clicked() {
                    task = Some(run(Action::Save(s.clone())));
                }
                if k == Kind::Music && ui.button("播放全部").disabled(s.ids.is_empty()).clicked()
                {
                    *queue = s
                        .ids
                        .iter()
                        .filter_map(|id| items.iter().find(|i| i.id == *id).cloned())
                        .collect();
                    task = queue.first().cloned().map(Task::Open);
                }
                ui.text(format!("{} 项", s.ids.len())).muted();
            });
            let mut remove = None;
            let mut up = None;
            for (i, id) in s.ids.iter().enumerate() {
                if let Some(item) = items.iter().find(|m| m.id == *id) {
                    ui.row().w_fill().gap(6).children(|ui| {
                        if ui.button(&item.title).w_fill().clicked() {
                            if k == Kind::Music {
                                *queue = s
                                    .ids
                                    .iter()
                                    .filter_map(|id| items.iter().find(|m| m.id == *id).cloned())
                                    .collect();
                            }
                            task = Some(Task::Open(item.clone()));
                        }
                        if k == Kind::Music && i > 0 && ui.button("上移").ghost().clicked() {
                            up = Some(i);
                        }
                        if ui.button("移除").ghost().clicked() {
                            remove = Some(i);
                        }
                    });
                }
            }
            if let Some(i) = remove {
                s.ids.remove(i);
            } else if let Some(i) = up {
                s.ids.swap(i, i - 1);
            }
            ui.heading("添加作品");
            ui.text_input(&mut self.search)
                .placeholder("按标题筛选")
                .w_fill();
            for item in items
                .iter()
                .filter(|m| m.kind == k && m.title.contains(&self.search))
            {
                if !s.ids.contains(&item.id) && ui.button(&item.title).ghost().w_fill().clicked() {
                    s.ids.push(item.id);
                }
            }
        } else {
            if ui
                .button(if k == Kind::Music {
                    "新建歌单"
                } else {
                    "新建收藏夹"
                })
                .primary()
                .clicked()
            {
                task = Some(run(Action::Open(Shelf::default())));
            }
            for row in &self.rows {
                ui.row().gap(8).w_fill().children(|ui| {
                    if ui.button(&row.name).w_fill().clicked() {
                        task = Some(run(Action::Open(row.clone())));
                    }
                    if ui
                        .button(if self.confirm == row.id {
                            "确认删除"
                        } else {
                            "删除"
                        })
                        .ghost()
                        .clicked()
                    {
                        if self.confirm == row.id {
                            task = Some(run(Action::Delete(row.id.clone())));
                        } else {
                            self.confirm = row.id.clone();
                        }
                    }
                });
            }
        }
        task
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn create_rename_and_delete_all_collection_types() {
        let data = tempfile::tempdir().unwrap();
        let client = Client::open(data.path().to_owned()).await.unwrap();
        for k in super::super::client::KINDS {
            let test = Shelf {
                name: "测试收藏".into(),
                ..Default::default()
            };
            execute(&client, k, Action::Save(test)).await.unwrap();
            let mut created = shelves(&client, k)
                .await
                .unwrap()
                .into_iter()
                .find(|v| v.name == "测试收藏")
                .unwrap();
            let id = created.id.clone();
            created.name = "新名称".into();
            execute(&client, k, Action::Save(created)).await.unwrap();
            assert!(
                shelves(&client, k)
                    .await
                    .unwrap()
                    .iter()
                    .any(|v| v.name == "新名称")
            );
            execute(&client, k, Action::Delete(id.clone()))
                .await
                .unwrap();
            assert!(
                !shelves(&client, k)
                    .await
                    .unwrap()
                    .iter()
                    .any(|v| v.id == id)
            );
        }
    }
}
