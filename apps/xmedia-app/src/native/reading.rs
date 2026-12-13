mod comments;
mod controls;
mod online;
mod panels;
pub(super) mod search;
mod strip;

use super::{Chapter, Item, Page, Section, Task, Worker, document::Block};
use axum::http::Method;
use cpui::{Color, IconName as Icon, Key, Ui};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct ReaderPrefs {
    font: i32,
    rate: f32,
    leading: f32,
    margin: i32,
    image_margin: i32,
    paragraph: i32,
    paper: u8,
    zoom: f32,
    rtl: bool,
    fit: bool,
    spread: bool,
    continuous: bool,
    indent: bool,
    header: bool,
    footer: bool,
    separator: bool,
    show_clock: bool,
    seconds: i32,
    tap_turns: bool,
    progress_bar: bool,
    select_text: bool,
    #[serde(skip)]
    path: PathBuf,
}
impl Default for ReaderPrefs {
    fn default() -> Self {
        Self {
            font: 24,
            rate: 1.,
            leading: 1.28,
            margin: 22,
            image_margin: 0,
            paragraph: 10,
            paper: 4,
            zoom: 1.,
            rtl: false,
            fit: false,
            spread: false,
            continuous: false,
            indent: true,
            header: false,
            footer: true,
            separator: true,
            show_clock: false,
            seconds: 12,
            tap_turns: true,
            progress_bar: true,
            select_text: false,
            path: PathBuf::new(),
        }
    }
}
impl ReaderPrefs {
    pub fn load(data: &Path) -> Self {
        let path = data.join("native_reader.json");
        let mut prefs: Self = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        prefs.path = path;
        prefs
    }
    pub fn save(&self) -> std::io::Result<()> {
        crate::atomic_fs::write_private_file_atomic(&self.path, &serde_json::to_vec(self)?)
    }
    pub(super) fn appearance(&self, base: cpui::Appearance) -> cpui::Appearance {
        match self.paper {
            2 => cpui::Appearance::Dark,
            1 | 3 | 5 => cpui::Appearance::Light,
            _ => base,
        }
    }
    pub(super) fn green_paper(&self) -> bool {
        matches!(self.paper, 3 | 4)
    }
    pub(super) fn colors(&self, ui: &Ui<'_>) -> (Color, Color) {
        match self.paper {
            1 => (Color::hex(0xf4ead2), Color::hex(0x453c2b)),
            2 => (Color::hex(0x182021), Color::hex(0xcfdad7)),
            3 => (Color::hex(0xe1eddd), Color::hex(0x233b2d)),
            4 if !ui.theme().is_dark() => (Color::hex(0xc0edc6), Color::hex(0x101611)),
            5 => (Color::hex(0xfffdf8), Color::hex(0x23221d)),
            _ => (ui.theme().surface, ui.theme().foreground),
        }
    }
    pub fn options(&mut self, ui: &mut Ui<'_>, image: bool) {
        if image {
            super::style::switch(ui, "连续条漫", &mut self.continuous);
            if self.continuous {
                self.spread = false;
                self.fit = false;
                self.zoom = 1.;
                return;
            }
            ui.row()
                .w_fill()
                .gap(8)
                .min_h(44)
                .items_center()
                .children(|ui| {
                    ui.text("缩放");
                    ui.slider(&mut self.zoom, 0.5..=3.)
                        .aria_label("缩放")
                        .step(0.1)
                        .w_fill();
                    ui.text(format!("{:.0}%", 100. * self.zoom));
                });
            super::style::switch(ui, "适应高度", &mut self.fit);
            super::style::switch(ui, "向右翻页", &mut self.rtl);
            super::style::switch(ui, "双页显示", &mut self.spread);
        } else {
            super::style::switch(ui, "长按选择文字", &mut self.select_text);
            ui.select(
                &mut self.paper,
                &[
                    (0, "跟随主题"),
                    (1, "羊皮纸"),
                    (2, "夜读"),
                    (3, "豆绿"),
                    (4, "护眼"),
                    (5, "米白"),
                ],
            )
            .w_fill();
            ui.row()
                .gap(8)
                .w_fill()
                .min_h(44)
                .items_center()
                .children(|ui| {
                    ui.text("字号");
                    ui.slider(&mut self.font, 12..=48)
                        .aria_label("字号")
                        .w_fill();
                    ui.text(self.font);
                });
            ui.row()
                .gap(8)
                .w_fill()
                .min_h(44)
                .items_center()
                .children(|ui| {
                    ui.text("行距");
                    ui.slider(&mut self.leading, 1.1..=2.6)
                        .step(0.05)
                        .aria_label("行距")
                        .w_fill();
                    ui.text(format!("{:.2}", self.leading));
                });
            ui.row()
                .gap(8)
                .w_fill()
                .min_h(44)
                .items_center()
                .children(|ui| {
                    ui.text("段距");
                    ui.slider(&mut self.paragraph, 0..=40)
                        .aria_label("段距")
                        .w_fill();
                    ui.text(self.paragraph);
                });
        }
        ui.row()
            .gap(8)
            .w_fill()
            .min_h(44)
            .items_center()
            .children(|ui| {
                ui.text("边距");
                ui.slider(
                    if image {
                        &mut self.image_margin
                    } else {
                        &mut self.margin
                    },
                    0..=72,
                )
                .aria_label("边距")
                .w_fill();
                ui.text(if image {
                    self.image_margin
                } else {
                    self.margin
                });
            });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Panel {
    Closed,
    Book,
    Style,
    Search,
    Auto,
    Speech,
    Comments,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
enum BookTab {
    Info,
    #[default]
    Contents,
    Marks,
    Notes,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
enum StyleTab {
    #[default]
    General,
    Menu,
    Info,
    More,
}
#[derive(Default)]
struct Tools {
    visible: bool,
    more_open: bool,
    menu_generation: u64,
    scrollable: bool,
    book: BookTab,
    style: StyleTab,
    reverse: bool,
    numbers: bool,
    locate: bool,
    note: String,
    confirm: String,
    seek: Option<f32>,
    timer: Option<Instant>,
    search: search::Search,
    highlight: Option<(usize, usize, String)>,
    reveal: Option<usize>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
struct Position {
    index: usize,
    num: u64,
    ratio: f32,
}
impl Position {
    fn at(index: usize, num: u64) -> Self {
        Self {
            index,
            num,
            ratio: 0.,
        }
    }
}
#[derive(Default)]
struct Effects {
    close: bool,
    task: Option<Task>,
    jump: Option<Position>,
}

pub struct Reader {
    pub item: Item,
    pub chapters: Vec<Chapter>,
    pub index: usize,
    pub num: u64,
    pub page: Option<Page>,
    preview: Option<online::Preview>,
    strip: strip::Strip,
    comments: comments::BookComments,
    panel: Panel,
    tools: Tools,
    marks: Value,
    pub rules: super::rules::Active,
    query: String,
    // The old page may still be on screen. Only loaded() consumes this ratio.
    pending_ratio: Option<f32>,
    restore: Option<f32>,
    layout: Option<(f32, f32, f32)>,
    reflow: bool,
    ratio: f32,
    dirty: Option<Instant>,
    label: String,
    fullscreen: bool,
    pub speech: super::speech::Speech,
    speech_error: String,
}
impl Reader {
    pub fn new(item: Item, chapters: Vec<Chapter>) -> Self {
        Self {
            item,
            chapters,
            index: 0,
            num: 1,
            page: None,
            preview: None,
            strip: Default::default(),
            comments: Default::default(),
            panel: Panel::Closed,
            tools: Tools::default(),
            marks: Value::Null,
            rules: Default::default(),
            query: String::new(),
            pending_ratio: None,
            restore: None,
            layout: None,
            reflow: false,
            ratio: 0.,
            dirty: None,
            label: String::new(),
            fullscreen: false,
            speech: Default::default(),
            speech_error: String::new(),
        }
    }
    fn resume_position(&self) -> Option<Position> {
        let (chapter, n) = self.item.resume?;
        let (i, p) = if let Some(id) = chapter {
            self.chapters
                .iter()
                .enumerate()
                .find_map(|(i, c)| match c.section {
                    Section::Pages(key, count) if key == id => Some((i, n.clamp(1, count.max(1)))),
                    _ => None,
                })?
        } else {
            ((n as usize).min(self.chapters.len().checked_sub(1)?), 1)
        };
        Some(Position {
            index: i,
            num: p,
            ratio: self.item.scroll.clamp(0., 1.),
        })
    }
    pub fn start_task(&mut self, prefs: &ReaderPrefs) -> Option<Task> {
        let position = self.resume_position().unwrap_or(Position::at(0, 1));
        self.read_task(position, prefs)
    }
    fn read_task(&mut self, position: Position, prefs: &ReaderPrefs) -> Option<Task> {
        let Position {
            index: i,
            num: p,
            ratio,
        } = position;
        self.chapters.get(i)?;
        self.pending_ratio = Some(ratio.clamp(0., 1.));
        if self.preview.is_some() {
            return self.request_preview(i, p);
        }
        Some(Task::Read(
            self.item.id,
            self.chapters[i].section.clone(),
            p,
            i,
            self.chapters.len(),
            prefs.spread,
        ))
    }
    pub fn loaded(&mut self, mut page: Page, index: usize, num: u64) {
        self.rules.clean(&mut page);
        self.speech.stop();
        self.speech_error.clear();
        self.tools.scrollable = false;
        self.tools.more_open = false;
        self.index = index;
        self.num = num;
        self.comments =
            comments::BookComments::new(&self.item, &self.chapters[index], index, &page);
        self.strip = Default::default();
        self.page = Some(page);
        self.panel = Panel::Closed;
        self.tools.visible = false;
        self.tools.seek = None;
        if self.tools.timer.is_some() {
            self.tools.timer = Some(Instant::now());
        }
        self.marks = Value::Null;
        if self
            .tools
            .highlight
            .as_ref()
            .is_some_and(|(chapter, _, _)| *chapter != index)
        {
            self.tools.highlight = None;
            self.tools.reveal = None;
        }
        self.ratio = self.pending_ratio.take().unwrap_or(0.);
        self.layout = None;
        self.restore = Some(self.ratio);
        self.item.scroll = self.ratio;
        self.dirty = Some(Instant::now());
    }
    fn marks_url(&self) -> String {
        match self.chapters[self.index].section {
            Section::Pages(id, _) => format!("/comic/chapters/{id}/bookmarks"),
            _ => format!("/book/books/{}/bookmarks", self.item.id),
        }
    }
    fn location(&self) -> Value {
        let chapter = &self.chapters[self.index];
        let (locator, page) = match &chapter.section {
            Section::Pages(_, _) => return json!({"page_number":self.num}),
            Section::Pdf(_, i) => (format!("page:{}", i + 1), Some(i + 1)),
            Section::Html(href) => (href.clone(), None),
            Section::Text(n) | Section::Tracked(n) => (format!("chapter:{n}"), None),
        };
        let progress = (self.index as f64 + self.ratio as f64) / self.chapters.len() as f64;
        json!({
            "locator": locator, "page_number": page, "chapter_index": self.index,
            "scroll_ratio": self.ratio, "progress_percent": 100. * progress,
        })
    }
    pub fn flush(&mut self, worker: &Worker, wake: &cpui::Waker) {
        if self.dirty.take().is_some() && self.preview.is_none() {
            let task = if let Section::Pages(id, _) = self.chapters[self.index].section {
                super::Command::Record(
                    Method::PUT,
                    format!("/comic/chapters/{id}/progress"),
                    json!({"current_page":self.num}),
                )
            } else {
                super::Command::Record(
                    Method::PUT,
                    format!("/book/books/{}/progress", self.item.id),
                    self.location(),
                )
            };
            let _ = worker.commands.send((task, wake.clone()));
        }
    }
    fn destination(&self, forward: bool, step: u64) -> Option<(usize, u64)> {
        let pages = |i: usize| match self.chapters[i].section {
            Section::Pages(_, n) => n.max(1),
            _ => 1,
        };
        if forward {
            if self.num + step <= pages(self.index) {
                Some((self.index, self.num + step))
            } else if self.index + 1 < self.chapters.len() {
                Some((self.index + 1, 1))
            } else {
                None
            }
        } else if self.num > 1 {
            Some((self.index, self.num.saturating_sub(step).max(1)))
        } else if self.index > 0 {
            Some((self.index - 1, pages(self.index - 1)))
        } else {
            None
        }
    }
    pub(super) fn failed(&mut self) {
        self.pending_ratio = None;
        self.tools.timer = None;
        self.tools.reveal = None;
    }
    pub(super) fn set_marks(&mut self, marks: Value) {
        self.marks = marks;
        self.label.clear();
        self.tools.note.clear();
        self.tools.confirm.clear();
    }
    fn picture(&self) -> bool {
        matches!(self.page, Some(Page::Image(_) | Page::Spread(..)))
    }
    fn jump_by(&self, forward: bool) -> Option<Position> {
        let step = if matches!(self.page, Some(Page::Spread(..))) {
            2
        } else {
            1
        };
        self.destination(forward, step)
            .map(|(i, n)| Position::at(i, n))
    }
    fn hide_panel(&mut self, ui: &mut Ui<'_>) {
        ui.clear_focus();
        ui.close_dialog("reader-tools");
        self.panel = Panel::Closed;
        self.tools.search.cancel();
        self.tools.confirm.clear();
    }
    fn back(&mut self, ui: &mut Ui<'_>, effects: &mut Effects) {
        if self.panel != Panel::Closed {
            self.hide_panel(ui);
        } else if self.tools.more_open {
            self.tools.menu_generation = self.tools.menu_generation.wrapping_add(1);
            self.tools.more_open = false;
        } else if self.tools.visible {
            self.tools.visible = false;
        } else if self.tools.timer.take().is_some() {
            ui.toast("已停止自动翻页");
        } else if self.fullscreen {
            ui.set_fullscreen(false);
            self.fullscreen = false;
        } else {
            effects.close = true;
        }
    }
    pub fn show(
        &mut self,
        ui: &mut Ui<'_>,
        prefs: &mut ReaderPrefs,
        width: f32,
        busy: bool,
        worker: &Worker,
        cover: &cpui::Bitmap,
    ) -> (bool, Option<Task>) {
        let mut effects = Effects::default();
        let old = prefs.clone();
        self.comments.poll(ui, worker);
        if prefs.continuous && self.picture() {
            self.prepare_strip(ui, worker);
        }
        if !busy && super::back(ui) {
            self.back(ui, &mut effects);
        }
        if self.page.is_none() {
            // Explicit "查看目录" or a chapter that failed to load. Opening the
            // directory must not record a visit to the first chapter.
            ui.column().fill().px(16).gap(8).children(|ui| {
                ui.row().w_fill().items_center().children(|ui| {
                    if controls::icon(ui, "返回", Icon::ArrowLeft, false) {
                        effects.close = true;
                    }
                    ui.text("目录").text_size(19).font_medium();
                });
                self.book_panel(ui, cover, busy, &mut effects);
            });
        } else {
            ui.stack().fill().children(|ui| {
                self.body(ui, prefs, width, busy, &mut effects);
                if self.tools.visible && self.panel == Panel::Closed {
                    ui.key(self.tools.menu_generation, |ui| {
                        ui.column()
                            .absolute()
                            .top(0)
                            .left(0)
                            .fill()
                            .items_center()
                            .children(|ui| {
                                ui.column().w(width).h_fill().children(|ui| {
                                    self.controls(ui, prefs, width, busy, &mut effects)
                                })
                            });
                    });
                } else {
                    self.tools.more_open = false;
                }
            });
            self.panels(ui, prefs, cover, busy, worker, &mut effects);
        }
        if old != *prefs {
            if let Err(e) = prefs.save() {
                ui.toast(format!("保存阅读设置失败 · {e}")).danger();
            }
            if (old.spread != prefs.spread || old.continuous != prefs.continuous) && self.picture()
            {
                effects.jump = Some(Position::at(self.index, self.num));
            } else if self.page.is_some() {
                self.restore = Some(self.ratio);
                self.reflow = true;
                ui.request_repaint();
            }
        }
        if effects.close {
            self.speech.stop();
            self.flush(worker, &ui.waker());
            if self.fullscreen {
                ui.set_fullscreen(false);
            }
            return (true, None);
        }
        if !busy && let Some(pos) = effects.jump {
            self.hide_panel(ui);
            self.tools.visible = false;
            if self.page.is_some()
                && pos.index == self.index
                && pos.num == self.num
                && old.spread == prefs.spread
                && old.continuous == prefs.continuous
            {
                self.restore = Some(pos.ratio);
                ui.request_repaint();
            } else {
                self.flush(worker, &ui.waker());
                effects.task = self.read_task(pos, prefs);
            }
        }
        if self
            .dirty
            .is_some_and(|at| at.elapsed() >= Duration::from_millis(600))
        {
            self.flush(worker, &ui.waker());
        } else if self.dirty.is_some() {
            ui.request_repaint_after(Duration::from_millis(610));
        }
        (false, effects.task)
    }
    fn body(
        &mut self,
        ui: &mut Ui<'_>,
        prefs: &mut ReaderPrefs,
        width: f32,
        busy: bool,
        effects: &mut Effects,
    ) {
        let comic = self.item.kind == super::client::Kind::Comic;
        let continuous = comic && prefs.continuous;
        let (paper, ink) = if comic {
            (Color::hex(0x101114), Color::hex(0xe5e7ed))
        } else {
            prefs.colors(ui)
        };
        let layout = (width, ui.window_size().1, ui.theme().text_scale);
        // Scroll metrics are from the preceding layout pass. Do not apply a
        // saved ratio to the old height when the text is being reflowed.
        let resized = self
            .layout
            .replace(layout)
            .is_some_and(|previous| previous != layout);
        let reflow = std::mem::take(&mut self.reflow) || resized;
        if reflow {
            self.restore.get_or_insert(self.ratio);
            ui.request_repaint();
        }
        let picture = self.picture();
        let pad = if picture {
            (prefs.image_margin.clamp(0, 72) as f32).min(width * 0.24)
        } else {
            (prefs.margin.clamp(0, 72) as f32).min(width * 0.24)
        };
        let available = (width - 2. * pad).max(60.);
        let current = &self.chapters[self.index];
        let mut clicked = false;
        let mut reveal_y = None;
        let mut comment = None;
        let mut chapter_comment = false;
        let mut context_open = false;
        let mut retry = None;
        let interactive = self.panel == Panel::Closed && !busy;
        let (area, hit) = ui
            .column()
            .fill()
            .items_center()
            .bg(paper)
            .children_with_response(|ui| {
                if prefs.header {
                    ui.column()
                        .w(width)
                        .children(|ui| self.info_line(ui, prefs, ink, None));
                }
                let (_, area) = ui.key(
                    (
                        self.item.id,
                        self.index,
                        if continuous { 0 } else { self.num },
                    ),
                    |ui| {
                        ui.scroll()
                            .fill()
                            .items_center()
                            .children_with_response(|ui| {
                                ui.column()
                                    .w(width)
                                    .gap(if picture { 0. } else { prefs.paragraph as f32 })
                                    .px(pad)
                                    .pt(if picture { 0 } else { 6 })
                                    .pb(if picture { 0 } else { 12 })
                                    .text_color(ink)
                                    .children(|ui| {
                                        if !picture {
                                            ui.column().w_fill().pb(12).children(|ui| {
                                                ui.text(&current.title)
                                                    .font_medium()
                                                    .text_size(
                                                        (prefs.font as f32 + 4.).clamp(22., 44.),
                                                    )
                                                    .text_color(ink)
                                                    .w_fill();
                                            });
                                        }
                                        let mut text_block =
                                        |ui: &mut Ui<'_>,
                                         s: &str,
                                         i: usize,
                                         heading: bool,
                                         quote: bool| {
                                            let focus = self.tools.highlight.as_ref().is_some_and(
                                                |(chapter, index, _)| {
                                                    *chapter == self.index && *index == i
                                                },
                                            );
                                            let (_, block) =
                                                ui.column().w_fill().children_with_response(|ui| {
                                                    let size = prefs.font as f32;
                                                    let height = size * prefs.leading;
                                                    let indented;
                                                    let text = if prefs.indent && !heading && !quote
                                                    {
                                                        indented =
                                                            format!("　　{}", s.trim_start());
                                                        indented.as_str()
                                                    } else {
                                                        s
                                                    };
                                                    if focus
                                                        && let Some((_, _, needle)) =
                                                            &self.tools.highlight
                                                        && let Some((a, b)) =
                                                            text.split_once(needle)
                                                    {
                                                        let rich = ui
                                                            .rich_text::<()>(|t| {
                                                                t.text(a);
                                                                t.text(needle)
                                                                    .bg(Color::hex(0xe9ab34)
                                                                        .alpha(0.5));
                                                                t.text(b);
                                                            })
                                                            .text_color(ink)
                                                            .text_size(size)
                                                            .line_height(height)
                                                            .w_fill();
                                                        clicked |= if prefs.select_text {
                                                            rich.selectable()
                                                        } else {
                                                            rich
                                                        }
                                                        .clicked();
                                                    } else if heading {
                                                        ui.text(s)
                                                            .font_medium()
                                                            .w_fill()
                                                            .text_size(size + 2.);
                                                    } else if !self.rules.annotated(
                                                        ui,
                                                        text,
                                                        size,
                                                        height,
                                                        ink,
                                                        prefs.select_text,
                                                    ) {
                                                        let line = ui
                                                            .text(text)
                                                            .w_fill()
                                                            .text_size(size)
                                                            .line_height(height)
                                                            .text_color(ink);
                                                        let line = if prefs.select_text {
                                                            line.selectable()
                                                        } else {
                                                            line
                                                        };
                                                        clicked |= if quote {
                                                            line.italic().clicked()
                                                        } else {
                                                            line.clicked()
                                                        };
                                                    }
                                                });
                                            if !heading {
                                                let menu = if interactive && !prefs.select_text {
                                                    ui.context_menu(&block).children(|ui| {
                                                        if ui
                                                            .menu_item("复制段落")
                                                            .icon(Icon::FileText)
                                                            .clicked()
                                                        {
                                                            ui.copy_text(s);
                                                        }
                                                        ui.menu_item("写段评")
                                                            .icon(Icon::MessageCircle)
                                                            .clicked()
                                                    })
                                                } else {
                                                    None
                                                };
                                                context_open |= menu.is_some();
                                                let count =
                                                    self.comments.badges.get(&i).map_or(0, |b| b.1);
                                                if menu == Some(true)
                                                    || (count > 0
                                                        && ui
                                                            .button(format!("{count} 条段评"))
                                                            .icon(Icon::MessageCircle)
                                                            .ghost()
                                                            .clicked())
                                                {
                                                    comment = Some((
                                                        i,
                                                        s.chars().take(120).collect::<String>(),
                                                    ));
                                                }
                                            }
                                            clicked |= block.clicked();
                                            if focus
                                                && self.tools.reveal == Some(i)
                                                && block.rect().h > 0.
                                            {
                                                reveal_y = Some(block.rect().y);
                                            }
                                        };
                                        match self.page.as_ref().expect("loaded page") {
                                            Page::Text(s) => {
                                                for (i, line) in s
                                                    .lines()
                                                    .enumerate()
                                                    .filter(|(_, line)| !line.trim().is_empty())
                                                {
                                                    if i == 0 && line.trim() == current.title.trim()
                                                    {
                                                        continue;
                                                    }
                                                    text_block(ui, line, i, false, false);
                                                }
                                            }
                                            Page::Document(parts) => {
                                                for (i, part) in parts.iter().enumerate() {
                                                    match part {
                                                        Block::Text(s) => {
                                                            text_block(ui, s, i, false, false)
                                                        }
                                                        Block::Heading(s)
                                                            if i == 0
                                                                && s.trim()
                                                                    == current.title.trim() => {}
                                                        Block::Heading(s) => {
                                                            text_block(ui, s, i, true, false)
                                                        }
                                                        Block::Quote(s) => {
                                                            text_block(ui, s, i, false, true)
                                                        }
                                                        Block::Picture(image) => {
                                                            let (w, h) = image.size();
                                                            let target = available.min(
                                                                w as f32
                                                                    / ui.scale_factor().max(1.),
                                                            );
                                                            ui.row()
                                                                .w_fill()
                                                                .center()
                                                                .py(4)
                                                                .children(|ui| {
                                                                    ui.image(image)
                                                                        .size(
                                                                            target,
                                                                            target * h as f32
                                                                                / w as f32,
                                                                        )
                                                                        .alt("章节插图");
                                                                });
                                                        }
                                                        Block::Missing(alt) => {
                                                            ui.text(alt).muted().w_fill();
                                                        }
                                                    }
                                                }
                                            }
                                            Page::Image(_) if continuous => {
                                                retry = self.strip.draw(ui, available);
                                            }
                                            Page::Image(first) | Page::Spread(first, _) => {
                                                let mut images = vec![first];
                                                if let Some(Page::Spread(_, second)) = &self.page {
                                                    images.push(second);
                                                }
                                                if prefs.rtl {
                                                    images.reverse();
                                                }
                                                let count = images.len() as f32;
                                                ui.scroll().flex_row().w_fill().children(|ui| {
                                                    for image in images {
                                                        let (w, h) = image.size();
                                                        let ratio = w as f32 / h as f32;
                                                        let mut size = available / count;
                                                        if prefs.fit {
                                                            size = size.min(
                                                                (ui.window_size().1 - 44.).max(80.)
                                                                    * ratio,
                                                            );
                                                        }
                                                        size *= prefs.zoom;
                                                        ui.image(image).size(size, size / ratio);
                                                    }
                                                });
                                            }
                                        }
                                        if !picture
                                            && ui
                                                .button("本章评论")
                                                .icon(Icon::MessageCircle)
                                                .ghost()
                                                .w_fill()
                                                .clicked()
                                        {
                                            chapter_comment = true;
                                        }
                                    });
                            })
                    },
                );
                if prefs.footer {
                    ui.column().w(width).children(|ui| {
                        self.info_line(
                            ui,
                            prefs,
                            ink,
                            Some(ui.scroll_metrics(&area).unwrap_or_default()),
                        )
                    });
                }
                area
            });
        if let Some(n) = retry {
            self.strip.retry(n);
            ui.request_repaint();
        }
        let mut turn = None;
        if interactive && (chapter_comment || comment.is_some()) {
            self.open_comments(comment);
        } else if interactive && !context_open {
            if ui.key_pressed(Key::Space) || ui.key_pressed(Key::Enter) {
                self.tools.timer = None;
                self.tools.visible = !self.tools.visible;
            }
            if ui.shortcut_pressed(cpui::Shortcut::command('f')) && !picture {
                self.panel = Panel::Search;
            }
            if ui.key_pressed(Key::Left) {
                effects.jump = self.jump_by(picture && prefs.rtl);
            }
            if ui.key_pressed(Key::Right) {
                effects.jump = self.jump_by(!picture || !prefs.rtl);
            }
            if ui.key_pressed(Key::PageDown) {
                turn = Some(true);
            }
            if ui.key_pressed(Key::PageUp) {
                turn = Some(false);
            }
            if clicked || hit.clicked() {
                let x = ui
                    .pointer()
                    .map(|(x, _)| (x - hit.rect().x) / hit.rect().w.max(1.))
                    .unwrap_or(0.5);
                if self.tools.visible || !prefs.tap_turns || (0.27..=0.73).contains(&x) {
                    self.tools.visible = !self.tools.visible;
                } else {
                    turn = Some((x > 0.5) ^ (picture && prefs.rtl));
                }
                if self.tools.visible {
                    self.tools.timer = None;
                }
            }
            if !continuous && let Some(pinch) = ui.pinch_on(&area) {
                if picture {
                    prefs.zoom = (prefs.zoom * pinch.factor).clamp(0.5, 3.);
                } else {
                    prefs.font = ((prefs.font as f32 * pinch.factor).round() as i32).clamp(12, 48);
                }
            }
        }
        if let Some(at) = self.tools.timer {
            let wait = Duration::from_secs(prefs.seconds.clamp(2, 120) as u64);
            if !interactive || !ui.window_focused() {
                self.tools.timer = Some(Instant::now());
            } else if at.elapsed() >= wait {
                turn = Some(true);
                self.tools.timer = Some(Instant::now());
            }
            ui.request_repaint_after(
                wait.saturating_sub(at.elapsed())
                    .max(Duration::from_millis(100)),
            );
        }
        if let Some(metrics) = ui.scroll_metrics(&area)
            && !reflow
            && self.pending_ratio.is_none()
        {
            let max = metrics.max_offset();
            self.tools.scrollable = max > 0.;
            let manual = if continuous {
                self.restore = None;
                self.strip.offset(available, metrics.offset)
            } else {
                None
            };
            let desired = if manual.is_some() {
                manual
            } else if let Some(y) = reveal_y {
                self.tools.reveal = None;
                self.restore = None;
                Some((metrics.offset + y - hit.rect().y - 16.).clamp(0., max))
            } else if let Some(ratio) = self.restore.take() {
                Some(max * ratio.clamp(0., 1.))
            } else if let Some(forward) = turn {
                let step = (metrics.viewport
                    - prefs.font as f32 * prefs.leading * ui.theme().text_scale)
                    .max(48.);
                let target = (metrics.offset + if forward { step } else { -step }).clamp(0., max);
                if (target - metrics.offset).abs() < 0.5 {
                    effects.jump = self.jump_by(forward);
                    if effects.jump.is_none() {
                        self.tools.timer = None;
                        ui.toast(if forward {
                            "已到末尾"
                        } else {
                            "已到开头"
                        });
                    }
                    None
                } else {
                    Some(target)
                }
            } else {
                None
            };
            // A matched heading may already be rendered as the chapter title.
            self.tools.reveal = None;
            if let Some(offset) = desired {
                ui.set_scroll_offset(&area, offset);
                ui.request_repaint();
            }
            if continuous && manual.is_none() && metrics.viewport > 0. {
                self.track_strip(
                    desired.unwrap_or(metrics.offset),
                    metrics.viewport,
                    available,
                    ui,
                );
            }
            let ratio = if max > 0. {
                desired.map_or(metrics.progress(), |v| v / max)
            } else {
                0.
            };
            if (ratio - self.ratio).abs() > 0.0001 {
                self.ratio = ratio;
                self.item.scroll = ratio;
                self.dirty = Some(Instant::now());
            }
        }
    }
    fn info_line(
        &self,
        ui: &mut Ui<'_>,
        prefs: &ReaderPrefs,
        ink: Color,
        metrics: Option<cpui::ScrollMetrics>,
    ) {
        let footer = metrics.is_some();
        if footer && prefs.separator {
            ui.row().h(1).w_fill().bg(ink.alpha(0.12)).children(|_| {});
        }
        ui.row()
            .w_fill()
            .px(14)
            .min_h(24)
            .items_center()
            .gap(10)
            .children(|ui| {
                ui.text(if footer {
                    &self.item.title
                } else {
                    &self.chapters[self.index].title
                })
                .text_color(ink.alpha(0.80))
                .text_size(12)
                .w_fill()
                .truncate();
                if let Some(m) = metrics {
                    let (current, total, ratio) = match self.chapters[self.index].section {
                        Section::Pages(_, total) => (
                            self.num,
                            total.max(1),
                            self.num as f32 / total.max(1) as f32,
                        ),
                        Section::Pdf(..) => (
                            (self.index + 1) as u64,
                            self.chapters.len() as u64,
                            (self.index + 1) as f32 / self.chapters.len() as f32,
                        ),
                        _ => {
                            let total = (m.extent / m.viewport.max(1.)).ceil().max(1.) as u64;
                            let current = 1 + (m.progress() * (total - 1) as f32).round() as u64;
                            (
                                current,
                                total,
                                (self.index as f32 + current as f32 / total as f32)
                                    / self.chapters.len() as f32,
                            )
                        }
                    };
                    ui.text(format!("{current}/{total}   {:.1}%", ratio * 100.))
                        .text_size(12)
                        .text_color(ink.alpha(0.80));
                }
                if prefs.show_clock && footer != prefs.header {
                    ui.text(chrono::Local::now().format("%H:%M"))
                        .text_size(12)
                        .text_color(ink);
                    ui.request_repaint_after(Duration::from_secs(30));
                }
            });
    }
}
