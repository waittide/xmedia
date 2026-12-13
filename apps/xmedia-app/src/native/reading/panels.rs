use super::controls::icon;
use super::*;
use crate::native::style;

impl Reader {
    pub(super) fn open_book(&mut self, tab: BookTab, effects: &mut Effects) {
        self.panel = Panel::Book;
        self.tools.book = tab;
        self.query.clear();
        self.tools.locate = true;
        self.tools.confirm.clear();
        if matches!(tab, BookTab::Marks | BookTab::Notes) {
            effects.task = Some(Task::Marks(self.marks_url(), None));
        }
    }
    pub(super) fn panels(
        &mut self,
        ui: &mut Ui<'_>,
        prefs: &mut ReaderPrefs,
        cover: &cpui::Bitmap,
        busy: bool,
        worker: &Worker,
        effects: &mut Effects,
    ) {
        if ui.dialog_dismissed("reader-tools") {
            self.panel = Panel::Closed;
            self.tools.search.cancel();
        }
        if self.panel != Panel::Closed && !ui.is_dialog_open("reader-tools") {
            ui.open_dialog("reader-tools");
        }
        let (w, h) = ui.window_size();
        let mobile = w < style::RAIL_START;
        let size = if !mobile {
            420.
        } else {
            match self.panel {
                Panel::Book | Panel::Comments => h * 0.82,
                Panel::Search => h * 0.93,
                Panel::Style => {
                    if self.picture() {
                        510.
                    } else {
                        452.
                    }
                }
                Panel::Auto | Panel::Speech => 292.,
                Panel::Closed => 400.,
            }
            .min(h - 8.)
        };
        ui.sheet("reader-tools")
            .side(if mobile {
                cpui::Side::Bottom
            } else {
                cpui::Side::Right
            })
            .size(size)
            .children(|ui| {
                let t = ui.theme();
                if self.panel == Panel::Closed {
                    return;
                }
                if self.panel == Panel::Book {
                    ui.row().w_fill().center().children(|ui| {
                        ui.column()
                            .w(32)
                            .h(4)
                            .rounded(2)
                            .bg(t.muted_foreground)
                            .children(|_| {});
                    });
                } else {
                    ui.row().w_fill().items_center().children(|ui| {
                        if icon(ui, "返回阅读", Icon::ArrowLeft, false) {
                            self.hide_panel(ui);
                        }
                        ui.text(match self.panel {
                            Panel::Book => "作品",
                            Panel::Comments => {
                                if self.comments.thread.is_paragraph() {
                                    "段评"
                                } else {
                                    "章评"
                                }
                            }
                            Panel::Style => {
                                if self.picture() {
                                    "图片显示"
                                } else {
                                    "阅读界面"
                                }
                            }
                            Panel::Search => {
                                if self.item.online {
                                    "本章搜索"
                                } else {
                                    "全文搜索"
                                }
                            }
                            Panel::Auto => "自动翻页",
                            Panel::Speech => "朗读",
                            Panel::Closed => "",
                        })
                        .text_size(17)
                        .font_medium()
                        .w_fill()
                        .truncate();
                        if ui.button("完成").ghost().clicked() {
                            self.hide_panel(ui);
                            self.tools.visible = false;
                        }
                    });
                }
                match self.panel {
                    Panel::Closed => (),
                    Panel::Book => self.book_panel(ui, cover, busy, effects),
                    Panel::Comments => {
                        ui.column()
                            .fill()
                            .pb(style::SHEET_BOTTOM)
                            .gap(6)
                            .children(|ui| {
                                self.comments.thread.show(ui, worker);
                            });
                    }
                    Panel::Style => {
                        let picture = self.picture();
                        ui.scroll().fill().children(|ui| {
                            ui.column()
                                .w_fill()
                                .gap(if self.tools.style == StyleTab::General {
                                    8
                                } else {
                                    style::ROW_GAP
                                })
                                .children(|ui| match self.tools.style {
                                    StyleTab::General if picture => prefs.options(ui, true),
                                    StyleTab::General => {
                                        ui.row()
                                            .w_fill()
                                            .gap(8)
                                            .items_center()
                                            .px(8)
                                            .rounded(6)
                                            .bg(t.muted)
                                            .children(|ui| {
                                                ui.text("字号").w_fill();
                                                if icon(
                                                    ui,
                                                    "减小字号",
                                                    Icon::Minus,
                                                    prefs.font <= 12,
                                                ) {
                                                    prefs.font -= 1;
                                                }
                                                ui.text(prefs.font)
                                                    .font_medium()
                                                    .tabular_nums(true);
                                                if icon(
                                                    ui,
                                                    "增大字号",
                                                    Icon::Plus,
                                                    prefs.font >= 48,
                                                ) {
                                                    prefs.font += 1;
                                                }
                                            });
                                        ui.column()
                                            .w_fill()
                                            .bg(t.muted)
                                            .rounded(8)
                                            .px(8)
                                            .pb(8)
                                            .children(|ui| {
                                                ui.row().w_fill().items_center().children(|ui| {
                                                    ui.text("背景").w_fill();
                                                    if icon(ui, "护眼", Icon::Eye, false) {
                                                        prefs.paper =
                                                            if prefs.paper == 4 { 0 } else { 4 };
                                                    }
                                                    if icon(
                                                        ui,
                                                        "日间或夜间",
                                                        if prefs.paper == 2 {
                                                            Icon::Sun
                                                        } else {
                                                            Icon::Moon
                                                        },
                                                        false,
                                                    ) {
                                                        prefs.paper =
                                                            if prefs.paper == 2 { 5 } else { 2 };
                                                    }
                                                });
                                                ui.row().w_fill().gap(6).children(|ui| {
                                                    for (id, name, bg, fg) in [
                                                        (0, "系统", t.surface, t.foreground),
                                                        (
                                                            4,
                                                            "护眼",
                                                            Color::hex(0xc0edc6),
                                                            Color::hex(0x101611),
                                                        ),
                                                        (
                                                            5,
                                                            "米白",
                                                            Color::hex(0xfffdf8),
                                                            Color::hex(0x23221d),
                                                        ),
                                                        (
                                                            1,
                                                            "羊皮",
                                                            Color::hex(0xf4ead2),
                                                            Color::hex(0x453c2b),
                                                        ),
                                                        (
                                                            2,
                                                            "夜间",
                                                            Color::hex(0x182021),
                                                            Color::hex(0xcfdad7),
                                                        ),
                                                    ] {
                                                        let active = prefs.paper == id;
                                                        let (tap, _) = ui
                                                            .column()
                                                            .w_fill()
                                                            .h(56)
                                                            .center()
                                                            .gap(5)
                                                            .bg(bg)
                                                            .rounded(6)
                                                            .border(
                                                                if active { 2 } else { 1 },
                                                                if active {
                                                                    t.accent
                                                                } else {
                                                                    t.border
                                                                },
                                                            )
                                                            .children_with_response(|ui| {
                                                                ui.text(name)
                                                                    .text_size(12)
                                                                    .text_color(fg);
                                                                if active {
                                                                    ui.icon(Icon::Check)
                                                                        .size(14)
                                                                        .text_color(fg);
                                                                }
                                                                style::button_target(ui, name, 56.)
                                                            });
                                                        if tap.clicked() {
                                                            prefs.paper = id;
                                                        }
                                                    }
                                                });
                                            });
                                        style::switch(ui, "首行缩进", &mut prefs.indent);
                                    }
                                    StyleTab::Menu => {
                                        style::switch(ui, "进度调节", &mut prefs.progress_bar);
                                        style::switch(ui, "点击两侧翻页", &mut prefs.tap_turns);
                                        ui.row().w_fill().items_center().gap(10).children(|ui| {
                                            ui.text("翻页间隔");
                                            ui.slider(&mut prefs.seconds, 2..=120)
                                                .aria_label("自动翻页秒数")
                                                .w_fill();
                                            ui.text(format!("{} 秒", prefs.seconds));
                                        });
                                    }
                                    StyleTab::Info => {
                                        style::switch(ui, "页眉 · 章节", &mut prefs.header);
                                        style::switch(ui, "页脚 · 书名与进度", &mut prefs.footer);
                                        style::switch(ui, "时间", &mut prefs.show_clock);
                                        style::switch(ui, "分隔线", &mut prefs.separator);
                                    }
                                    StyleTab::More => {
                                        if picture {
                                            style::switch(ui, "显示页脚", &mut prefs.footer);
                                            ui.text("纸张");
                                            ui.select(
                                                &mut prefs.paper,
                                                &[
                                                    (0, "跟随主题"),
                                                    (2, "夜读"),
                                                    (4, "护眼"),
                                                    (5, "米白"),
                                                ],
                                            )
                                            .w_fill();
                                        } else {
                                            prefs.options(ui, false);
                                        }
                                    }
                                });
                        });
                        ui.column()
                            .w_fill()
                            .pt(4)
                            .pb(if mobile { style::SHEET_BOTTOM } else { 0 })
                            .children(|ui| {
                                ui.segmented(&mut self.tools.style)
                                    .aria_label("阅读设置分类")
                                    .w_fill()
                                    .children(|g| {
                                        g.item(StyleTab::General, "全局");
                                        g.item(StyleTab::Menu, "菜单");
                                        g.item(StyleTab::Info, "信息");
                                        g.item(StyleTab::More, "更多");
                                    });
                            });
                    }
                    Panel::Search => self.search_panel(ui, worker, effects),
                    Panel::Speech | Panel::Auto => {
                        ui.scroll().fill().children(|ui| {
                            ui.column()
                                .w_fill()
                                .gap(16)
                                .pb(style::SHEET_BOTTOM)
                                .children(|ui| {
                                    if self.panel == Panel::Speech {
                                        ui.text(format!("语速  {:.1} ×", prefs.rate));
                                        ui.slider(&mut prefs.rate, 0.5..=2.)
                                            .step(0.1)
                                            .aria_label("语速")
                                            .w_fill();
                                        if !self.speech_error.is_empty() {
                                            ui.text(&self.speech_error)
                                                .w_fill()
                                                .text_color(t.danger);
                                        }
                                        if ui
                                            .button("开始朗读")
                                            .icon(Icon::VolumeHigh)
                                            .primary()
                                            .w_fill()
                                            .clicked()
                                            && let Some(page) = &self.page
                                        {
                                            match self.speech.read(page, prefs.rate) {
                                                Ok(()) => {
                                                    self.hide_panel(ui);
                                                    self.tools.visible = false;
                                                    self.speech_error.clear();
                                                }
                                                Err(e) => self.speech_error = e.to_string(),
                                            }
                                        }
                                    } else {
                                        ui.text(format!("每 {} 秒翻页", prefs.seconds));
                                        ui.slider(&mut prefs.seconds, 2..=120)
                                            .aria_label("翻页间隔")
                                            .w_fill();
                                        if ui.button("开始自动翻页").primary().w_fill().clicked()
                                        {
                                            self.hide_panel(ui);
                                            self.tools.visible = false;
                                            self.tools.timer = Some(Instant::now());
                                            ui.request_repaint();
                                        }
                                    }
                                });
                        });
                    }
                }
            });
    }
    pub(super) fn book_panel(
        &mut self,
        ui: &mut Ui<'_>,
        cover: &cpui::Bitmap,
        busy: bool,
        effects: &mut Effects,
    ) {
        let t = ui.theme();
        let comic = matches!(self.chapters[self.index].section, Section::Pages(..));
        let loaded = self.page.is_some();
        if ui.window_size().1 > 470. {
            ui.row().w_fill().items_center().gap(12).children(|ui| {
                ui.column()
                    .size(42, 59)
                    .rounded(4)
                    .overflow_hidden()
                    .children(|ui| {
                        ui.image(cover).size(42, 59).alt(&self.item.title);
                    });
                ui.column().w_fill().gap(4).children(|ui| {
                    ui.text(&self.item.title)
                        .text_size(16)
                        .font_medium()
                        .w_fill()
                        .truncate();
                    ui.text(&self.chapters[self.index].title)
                        .muted()
                        .text_size(13)
                        .w_fill()
                        .truncate();
                });
                ui.text(format!("{} / {}", self.index + 1, self.chapters.len()))
                    .text_size(13);
            });
        }
        if loaded {
            let mut book = self.tools.book;
            ui.segmented(&mut book)
                .aria_label("作品面板")
                .w_fill()
                .children(|g| {
                    g.item(BookTab::Info, "信息");
                    g.item(BookTab::Contents, "目录");
                    if self.preview.is_none() {
                        g.item(BookTab::Marks, "书签");
                    }
                    if self.preview.is_none() && !comic {
                        g.item(BookTab::Notes, "笔记");
                    }
                });
            if book != self.tools.book && !busy {
                self.open_book(book, effects);
            }
        }
        match self.tools.book {
            BookTab::Info => {
                ui.scroll().fill().children(|ui| {
                    ui.column()
                        .w_fill()
                        .gap(8)
                        .pb(style::SHEET_BOTTOM)
                        .children(|ui| {
                            for (key, value) in [
                                ("书名", self.item.title.clone()),
                                ("作者", self.item.detail.clone()),
                                ("格式", self.item.format.to_uppercase()),
                                ("当前章节", self.chapters[self.index].title.clone()),
                            ] {
                                if !value.is_empty() {
                                    ui.column()
                                        .w_fill()
                                        .bg(t.surface)
                                        .p(12)
                                        .rounded(6)
                                        .gap(5)
                                        .children(|ui| {
                                            ui.text(key).text_color(t.accent).text_size(13);
                                            ui.text(value).selectable().w_fill();
                                        });
                                }
                            }
                        });
                });
            }
            BookTab::Contents => {
                ui.row().w_fill().items_center().gap(4).children(|ui| {
                    if ui
                        .text_input(&mut self.query)
                        .aria_label("搜索目录")
                        .placeholder("搜索章节…")
                        .icon(Icon::Search)
                        .w_fill()
                        .changed()
                    {
                        self.tools.locate = false;
                    }
                    if icon(ui, "定位当前章节", Icon::Compass, false) {
                        self.query.clear();
                        self.tools.locate = true;
                    }
                    if icon(ui, "章节序号", Icon::ListOrdered, false) {
                        self.tools.numbers = !self.tools.numbers;
                    }
                    if icon(ui, "切换排序", Icon::Sort, false) {
                        self.tools.reverse = !self.tools.reverse;
                        self.tools.locate = true;
                    }
                });
                let current = if loaded {
                    self.index
                } else {
                    self.resume_position().map_or(0, |p| p.index)
                };
                let query = self.query.trim().to_lowercase();
                let mut count = 0;
                ui.key((&query, self.tools.reverse), |ui| {
                    ui.scroll().fill().children(|ui| {
                        ui.column()
                            .w_fill()
                            .gap(2)
                            .pb(style::SHEET_BOTTOM)
                            .children(|ui| {
                                for n in 0..self.chapters.len() {
                                    let i = if self.tools.reverse {
                                        self.chapters.len() - 1 - n
                                    } else {
                                        n
                                    };
                                    let ch = &self.chapters[i];
                                    if !query.is_empty()
                                        && !ch.title.to_lowercase().contains(&query)
                                    {
                                        continue;
                                    }
                                    count += 1;
                                    let active = current == i;
                                    let (target, row) = ui
                                        .row()
                                        .w_fill()
                                        .min_h(48)
                                        .px(12)
                                        .py(8)
                                        .gap(10)
                                        .items_center()
                                        .rounded(6)
                                        .bg(if active { t.secondary } else { t.surface })
                                        .hover(|s| s.bg(t.muted))
                                        .children_with_response(|ui| {
                                            if self.tools.numbers {
                                                ui.text(i + 1).muted().text_size(13);
                                            }
                                            ui.text(&ch.title)
                                                .text_color(if active {
                                                    t.secondary_foreground
                                                } else {
                                                    t.foreground
                                                })
                                                .w_fill()
                                                .line_clamp(2);
                                            if active {
                                                ui.icon(Icon::Check).size(17).text_color(t.accent);
                                            }
                                            style::button_target(ui, &ch.title, 48.)
                                        });
                                    if active && self.tools.locate {
                                        ui.scroll_into_view(&row);
                                        self.tools.locate = false;
                                    }
                                    if (row.clicked() || target.clicked()) && !busy {
                                        effects.jump = Some(if active {
                                            self.resume_position()
                                                .unwrap_or_else(|| Position::at(i, 1))
                                        } else {
                                            Position::at(i, 1)
                                        });
                                    }
                                }
                                if count == 0 {
                                    ui.text("没有匹配的章节").muted();
                                }
                            });
                    })
                });
            }
            BookTab::Marks | BookTab::Notes => self.mark_panel(ui, comic, busy, effects),
        }
    }
    fn mark_panel(&mut self, ui: &mut Ui<'_>, comic: bool, busy: bool, effects: &mut Effects) {
        let notes = self.tools.book == BookTab::Notes;
        ui.row().w_fill().items_center().gap(6).children(|ui| {
            let placeholder = if notes {
                "输入笔记"
            } else {
                "书签名（可选）"
            };
            let entry = if notes {
                &mut self.tools.note
            } else {
                &mut self.label
            };
            ui.text_input(entry)
                .aria_label(placeholder)
                .placeholder(placeholder)
                .w_fill();
            if ui
                .button(if notes { "记笔记" } else { "添加书签" })
                .primary()
                .disabled(busy || notes && entry.trim().is_empty())
                .clicked()
            {
                let mut body = self.location();
                body["title"] = json!(if notes || self.label.trim().is_empty() {
                    &self.chapters[self.index].title
                } else {
                    &self.label
                });
                if notes {
                    body["note"] = json!(self.tools.note.trim());
                }
                let url = self.marks_url();
                effects.task = Some(Task::Marks(url.clone(), Some((Method::POST, url, body))));
            }
        });
        if ui.window_size().1 > 460. {
            ui.text_input(&mut self.query)
                .w_fill()
                .icon(Icon::Search)
                .placeholder("筛选");
        }
        let query = self.query.trim().to_lowercase();
        let url = self.marks_url();
        ui.scroll().fill().children(|ui| {
            ui.column()
                .w_fill()
                .gap(6)
                .pb(style::SHEET_BOTTOM)
                .children(|ui| {
                    let mut count = 0;
                    for mark in self.marks.as_array().into_iter().flatten() {
                        let title = mark["title"].as_str().unwrap_or("书签");
                        let note = mark["note"].as_str().unwrap_or_default();
                        if notes == note.is_empty()
                            || !format!("{title} {note}").to_lowercase().contains(&query)
                        {
                            continue;
                        }
                        let Some(id) = mark["id"].as_str() else {
                            continue;
                        };
                        count += 1;
                        ui.row().w_fill().items_center().gap(6).children(|ui| {
                            let (target, row) = ui
                                .column()
                                .w_fill()
                                .gap(5)
                                .py(10)
                                .children_with_response(|ui| {
                                    ui.text(title).font_medium().w_fill().truncate();
                                    if notes {
                                        ui.text(note).w_fill().muted();
                                    }
                                    style::button_target(ui, title, 44.)
                                });
                            if (row.clicked() || target.clicked()) && !busy {
                                let loc = &mark["location"];
                                effects.jump = Some(if comic {
                                    Position::at(
                                        self.index,
                                        mark["page_number"].as_u64().unwrap_or(1),
                                    )
                                } else {
                                    Position {
                                        index: loc["chapter_index"].as_u64().unwrap_or_default()
                                            as usize,
                                        num: 1,
                                        ratio: loc["scroll_ratio"].as_f64().unwrap_or_default()
                                            as f32,
                                    }
                                });
                            }
                            let confirm = self.tools.confirm == id;
                            if ui
                                .button(if confirm { "确认删除" } else { "删除" })
                                .ghost()
                                .disabled(busy)
                                .clicked()
                            {
                                if confirm {
                                    let kind = if comic { "comic" } else { "book" };
                                    effects.task = Some(Task::Marks(
                                        url.clone(),
                                        Some((
                                            Method::DELETE,
                                            format!("/{kind}/bookmarks/{id}"),
                                            Value::Null,
                                        )),
                                    ));
                                } else {
                                    self.tools.confirm = id.into();
                                }
                            }
                        });
                    }
                    if !busy && count == 0 {
                        ui.text(if notes {
                            "暂无笔记"
                        } else {
                            "暂无书签"
                        })
                        .muted();
                    }
                });
        });
    }
}
