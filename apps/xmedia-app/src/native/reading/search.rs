use super::*;
use crate::native::{Client, Command, document::searchable_epub, rules::Active};
use tokio::sync::mpsc;

const MAX_RESULTS: usize = 200;
struct Hit {
    chapter: usize,
    block: usize,
    excerpt: String,
}
#[derive(Default)]
pub(super) struct Search {
    input: String,
    term: String,
    hits: Vec<Hit>,
    skipped: usize,
    pending: Option<mpsc::UnboundedReceiver<Event>>,
}
enum Event {
    Found(Vec<Hit>),
    Skipped,
}
pub(in crate::native) struct Request {
    id: uuid::Uuid,
    sections: Vec<Section>,
    term: String,
    rules: Active,
    send: mpsc::UnboundedSender<Event>,
}
fn matches(page: &Page, chapter: usize, term: &str, limit: usize) -> Vec<Hit> {
    let mut hits = vec![];
    let mut check = |block: usize, text: &str| {
        if let Some((left, right)) = text.split_once(term) {
            let prefix = left.char_indices().rev().nth(18).map_or(0, |(n, _)| n);
            let suffix = right.char_indices().nth(36).map_or(right.len(), |(n, _)| n);
            hits.push(Hit {
                chapter,
                block,
                excerpt: format!("{}{term}{}", &left[prefix..], &right[..suffix]),
            });
        }
        hits.len() >= limit
    };
    match page {
        Page::Text(s) => {
            for (i, line) in s.lines().enumerate() {
                if check(i, line) {
                    break;
                }
            }
        }
        Page::Document(parts) => {
            for (i, b) in parts.iter().enumerate() {
                if let Block::Text(s) | Block::Heading(s) | Block::Quote(s) = b
                    && check(i, s)
                {
                    break;
                }
            }
        }
        _ => (),
    }
    hits
}
impl Request {
    pub(in crate::native) async fn run(self, c: Client, wake: cpui::Waker) {
        let mut remaining = MAX_RESULTS;
        for (i, section) in self.sections.iter().enumerate() {
            if remaining == 0 || self.send.is_closed() {
                break;
            }
            let read = async {
                match section {
                    Section::Html(href) => searchable_epub(&c, self.id, href).await,
                    Section::Text(_) => c.page(self.id, section, 1).await,
                    _ => anyhow::bail!("无法搜索此章节"),
                }
            };
            let page = tokio::select! {_=self.send.closed()=>break,result=read=>result};
            let event = match page {
                Ok(mut page) => {
                    self.rules.clean(&mut page);
                    let hits = matches(&page, i, &self.term, remaining);
                    remaining -= hits.len();
                    if hits.is_empty() {
                        continue;
                    }
                    Event::Found(hits)
                }
                Err(_) => Event::Skipped,
            };
            if self.send.send(event).is_err() {
                break;
            }
            wake.wake();
        }
        drop(self.send);
        wake.wake();
    }
}
impl Search {
    pub(super) fn cancel(&mut self) {
        self.pending = None;
    }
    fn receive(&mut self) {
        if let Some(rx) = &mut self.pending {
            loop {
                match rx.try_recv() {
                    Ok(Event::Found(hits)) => self.hits.extend(hits),
                    Ok(Event::Skipped) => self.skipped += 1,
                    Err(mpsc::error::TryRecvError::Empty) => break,
                    Err(mpsc::error::TryRecvError::Disconnected) => {
                        self.pending = None;
                        break;
                    }
                }
            }
        }
    }
}
impl Reader {
    pub(super) fn search_panel(&mut self, ui: &mut Ui<'_>, worker: &Worker, effects: &mut Effects) {
        let s = &mut self.tools.search;
        s.receive();
        let mut submit = false;
        ui.row().w_fill().gap(6).children(|ui| {
            submit = ui
                .text_input(&mut s.input)
                .icon(Icon::Search)
                .placeholder("搜索正文…")
                .aria_label("关键词")
                .w_fill()
                .autofocus()
                .submitted();
            if s.pending.is_some() {
                if ui.button("停止").clicked() {
                    s.cancel();
                }
            } else {
                submit |= ui
                    .button("搜索")
                    .primary()
                    .disabled(s.input.trim().is_empty())
                    .clicked();
            }
        });
        if submit && !s.input.trim().is_empty() {
            ui.clear_focus();
            s.cancel();
            s.term = s.input.trim().chars().take(100).collect();
            s.hits.clear();
            s.skipped = 0;
            if self.item.online {
                if let Some(page) = &self.page {
                    s.hits = matches(page, self.index, &s.term, MAX_RESULTS);
                }
            } else {
                let (send, receive) = mpsc::unbounded_channel();
                s.pending = Some(receive);
                let req = Request {
                    id: self.item.id,
                    term: s.term.clone(),
                    sections: self.chapters.iter().map(|c| c.section.clone()).collect(),
                    rules: self.rules.clone(),
                    send,
                };
                if worker
                    .commands
                    .send((Command::Find(req), ui.waker()))
                    .is_err()
                {
                    s.cancel();
                    ui.toast("搜索服务不可用").danger();
                }
            }
        }
        if !s.term.is_empty() {
            let note = if s.pending.is_some() {
                "搜索中".to_string()
            } else if s.hits.len() == MAX_RESULTS {
                "仅显示前 200 段".into()
            } else {
                format!("{} 段匹配", s.hits.len())
            };
            ui.text(note).muted();
            if s.skipped > 0 {
                ui.text(format!("{} 章读取失败", s.skipped)).muted();
            }
        }
        ui.scroll().fill().children(|ui| {
            ui.column()
                .w_fill()
                .gap(8)
                .pb(crate::native::style::SHEET_BOTTOM)
                .children(|ui| {
                    for hit in &s.hits {
                        let (target, row) = ui
                            .column()
                            .w_fill()
                            .p(10)
                            .gap(6)
                            .bg_surface()
                            .rounded(6)
                            .children_with_response(|ui| {
                                ui.text(&self.chapters[hit.chapter].title)
                                    .font_medium()
                                    .truncate()
                                    .w_fill();
                                ui.text(&hit.excerpt).w_fill().line_clamp(3);
                                crate::native::style::button_target(ui, &hit.excerpt, 48.)
                            });
                        if row.clicked() || target.clicked() {
                            self.tools.highlight = Some((hit.chapter, hit.block, s.term.clone()));
                            self.tools.reveal = Some(hit.block);
                            effects.jump = Some(Position::at(hit.chapter, 1));
                        }
                    }
                });
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_text_and_epub_indices_and_limits_results() {
        let results = matches(&Page::Text("\n第一个海岛\n另一座海岛".into()), 2, "海岛", 1);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].block, 1);
        assert_eq!(results[0].chapter, 2);
        let rows = matches(
            &Page::Document(vec![
                Block::Missing("image".into()),
                Block::Text("书里的海岛".repeat(30)),
            ]),
            0,
            "海岛",
            5,
        );
        assert_eq!(rows[0].block, 1);
        assert!(rows[0].excerpt.contains("海岛"));
    }
}
