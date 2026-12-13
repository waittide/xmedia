use super::*;
use connections::str_at;
use serde_json::Value;
use uuid::Uuid;

#[derive(Default)]
pub(super) struct Marks {
    pub(super) data: Value,
    query: String,
    confirm: String,
}
fn bookmark_item(row: &Value, items: &[Item], kind: Kind) -> Option<Item> {
    let m = &row["bookmark"];
    let id = match kind {
        Kind::Book => &m["book_id"],
        Kind::Comic => &m["series_id"],
        Kind::Music => &row["track"]["id"],
        Kind::Video => return None,
    };
    let id = id.as_str()?.parse::<Uuid>().ok()?;
    let mut item = items.iter().find(|v| v.id == id && v.kind == kind)?.clone();
    if kind == Kind::Music {
        item.position = row["position_ms"].as_u64().unwrap_or(0) / 1000;
    } else if kind == Kind::Comic {
        item.resume = Some((
            Some(m["chapter_id"].as_str()?.parse().ok()?),
            m["page_number"].as_u64()?.max(1),
        ));
        item.scroll = 0.;
    } else {
        let loc = &m["location"];
        item.resume = Some((None, loc["chapter_index"].as_u64().unwrap_or_default()));
        item.scroll = loc["scroll_ratio"].as_f64().unwrap_or(0.).clamp(0., 1.) as f32;
    }
    Some(item)
}
impl Library {
    pub(super) fn all_marks(&mut self, ui: &mut Ui<'_>) {
        let kind = self.kind();
        let mut open = None;
        let mut delete = None;
        ui.text_input(&mut self.marks.query)
            .placeholder("搜索作品、书签或笔记")
            .w_fill()
            .icon(Icon::Search);
        let query = self.marks.query.trim().to_lowercase();
        let mut count = 0;
        for row in self.marks.data.as_array().into_iter().flatten() {
            let m = &row["bookmark"];
            let id = if kind == Kind::Music {
                str_at(&row["track"], "id")
            } else {
                str_at(m, "id")
            };
            let title = match kind {
                Kind::Book => str_at(row, "book_title"),
                Kind::Music => str_at(&row["track"], "title"),
                _ => str_at(row, "series_title"),
            };
            let label = if kind == Kind::Music {
                format!(
                    "{} · {} 秒",
                    str_at(row, "comment"),
                    row["position_ms"].as_u64().unwrap_or(0) / 1000
                )
            } else {
                format!("{} {}", str_at(m, "title"), str_at(m, "note"))
            };
            if !format!("{title} {label}").to_lowercase().contains(&query) {
                continue;
            }
            count += 1;
            ui.row().w_fill().items_center().gap(10).children(|ui| {
                let (_, hit) = ui
                    .column()
                    .w_fill()
                    .gap(5)
                    .py(10)
                    .children_with_response(|ui| {
                        ui.text(title).font_medium().truncate().w_fill();
                        ui.text(label.trim())
                            .text_size(13)
                            .muted()
                            .w_fill()
                            .line_clamp(2);
                    });
                if hit.clicked() {
                    open = Some(row);
                }
                if ui
                    .button(if self.marks.confirm == id {
                        "确认删除"
                    } else {
                        "删除"
                    })
                    .ghost()
                    .disabled(self.busy || id.is_empty())
                    .clicked()
                {
                    if self.marks.confirm == id {
                        delete = Some(id.to_string());
                    } else {
                        self.marks.confirm = id.to_string();
                    }
                }
            });
        }
        if count == 0 {
            ui.text("暂无书签").muted();
        }
        if let Some(row) = open {
            if let Some(item) = bookmark_item(row, &self.items, kind) {
                self.open_item(ui, item, shelf::Action::Resume);
            } else {
                self.error = "作品不在当前媒体库，请刷新后再试".into();
            }
        }
        if let Some(id) = delete {
            let base = format!("/{}/bookmarks", kind.as_str());
            let endpoint = format!("{base}/{}", connections::encode(&id));
            self.marks.confirm.clear();
            self.send(
                ui,
                Task::Marks(
                    base,
                    Some((
                        axum::http::Method::DELETE,
                        endpoint,
                        serde_json::Value::Null,
                    )),
                ),
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bookmark_uses_its_own_locator_instead_of_the_last_page() {
        let id = Uuid::new_v4();
        let book = Item::parse(
            Kind::Book,
            &serde_json::json!({"id":id,"metadata":{"title":"Reading"}}),
        )
        .unwrap();
        let mark = serde_json::json!({"bookmark":{"book_id":id,"location":{"chapter_index":4,"scroll_ratio":0.7}}});
        let entry = bookmark_item(&mark, &[book], Kind::Book).unwrap();
        assert_eq!(entry.resume, Some((None, 4)));
        assert_eq!(entry.scroll, 0.7);
    }
}
