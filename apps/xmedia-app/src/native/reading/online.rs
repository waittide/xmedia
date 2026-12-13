//! Plugin previews use the regular reader without creating a library entry.
use super::*;
use crate::native::{
    client::Kind,
    connections::{list, str_at},
    explore::{Action, View},
};
use anyhow::{Context, Result, ensure};

pub(super) struct Preview {
    detail: Value,
    pub(super) pages: Value,
}
impl Reader {
    pub(in crate::native) fn preview_idle(&mut self) {
        if self.preview.is_some() && self.pending_ratio.is_some() {
            self.failed();
        }
    }
    pub(in crate::native) fn from_plugin(kind: Kind, detail: Value) -> Result<Self> {
        let mut chapters = vec![];
        for (i, ch) in list(&detail, "chapters").iter().enumerate() {
            let section = if kind == Kind::Book {
                Section::Tracked(ch["index"].as_u64().unwrap_or(i as u64))
            } else {
                Section::Pages(uuid::Uuid::new_v4(), 1)
            };
            let title = str_at(ch, "title");
            chapters.push(Chapter {
                title: if title.is_empty() {
                    format!("第 {} 章", i + 1)
                } else {
                    title.to_owned()
                },
                section,
            });
        }
        ensure!(!chapters.is_empty(), "没有可阅读的章节");
        let mut item = Item::parse(
            kind,
            &json!({"id":uuid::Uuid::new_v4(),"metadata":{"title":detail["title"]},"title":detail["title"],"format":"online"}),
        )?;
        item.online = true;
        item.detail = str_at(&detail, "author").to_owned();
        if item.title == "未命名" && detail["name"].is_string() {
            item.title = str_at(&detail, "name").to_owned();
        }
        let mut tracking = json!({"source_id":detail["source_id"],"book_url":detail["book_url"],"detail_url":detail["detail_url"]});
        if tracking["book_url"].is_null() {
            tracking["book_url"] = detail["url"].clone();
        }
        item.tracking = Some(Box::new(tracking));
        let mut reader = Self::new(item, chapters);
        reader.preview = Some(Preview {
            detail,
            pages: Value::Null,
        });
        Ok(reader)
    }
    pub(in crate::native) fn plugin_page(&mut self, view: View) -> Result<()> {
        let View::Chapter(data, index, page, bitmap) = view else {
            anyhow::bail!("章节格式错误")
        };
        let preview = self.preview.as_mut().context("阅读已结束")?;
        let chapter = self.chapters.get_mut(index).context("章节不存在")?;
        if let Some(t) = &mut self.item.tracking {
            t["chapter_url"] = preview.detail["chapters"][index]["url"].clone();
        }
        let body = if let Some(image) = bitmap {
            if let Section::Pages(_, n) = &mut chapter.section {
                *n = list(&data, "pages").len() as u64;
            }
            preview.pages = data;
            Page::Image(image)
        } else {
            Page::Text(
                data["content"]["content"]
                    .as_str()
                    .context("没有正文")?
                    .into(),
            )
        };
        self.loaded(body, index, page as u64 + 1);
        Ok(())
    }
    pub(super) fn request_preview(&self, i: usize, p: u64) -> Option<Task> {
        let preview = self.preview.as_ref()?;
        let data = if self.item.kind == Kind::Comic
            && i == self.index
            && preview.pages["pages"].is_array()
        {
            preview.pages.clone()
        } else {
            let mut detail = preview.detail.clone();
            let chapters = detail.as_object_mut()?.remove("chapters")?;
            let ch = chapters.get(i)?;
            json!({"source_id":detail["source_id"],"chapter_url":ch["url"],"chapter":ch,"book":detail,"comic":detail,"comic_url":detail["comic_url"]})
        };
        Some(Task::Online(
            self.item.kind,
            Box::new(Action::Read(data, i, p.saturating_sub(1) as usize)),
        ))
    }
}
