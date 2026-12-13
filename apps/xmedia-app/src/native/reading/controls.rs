use super::*;

pub(super) fn icon(ui: &mut Ui<'_>, label: &str, symbol: Icon, disabled: bool) -> bool {
    ui.button(label)
        .icon(symbol)
        .icon_only()
        .large()
        .tooltip(label)
        .aria_label(label)
        .ghost()
        .disabled(disabled)
        .clicked()
}

impl Reader {
    fn can_seek(&self) -> bool {
        match self.chapters[self.index].section {
            Section::Pages(_, count) => count > 1,
            _ => self.chapters.len() > 1 || self.tools.scrollable,
        }
    }
    fn seek_position(&self, fraction: f32) -> Position {
        let f = fraction.clamp(0., 1.);
        if let Section::Pages(_, n) = self.chapters[self.index].section {
            Position::at(
                self.index,
                1 + (f * n.saturating_sub(1) as f32).round() as u64,
            )
        } else if self.chapters.len() == 1 {
            Position {
                ratio: f,
                ..Position::at(0, 1)
            }
        } else {
            Position::at((f * (self.chapters.len() - 1) as f32).round() as usize, 1)
        }
    }
    fn seek_fraction(&self) -> f32 {
        match self.chapters[self.index].section {
            Section::Pages(_, n) => {
                self.num.saturating_sub(1) as f32 / n.saturating_sub(1).max(1) as f32
            }
            _ if self.chapters.len() == 1 => self.ratio,
            _ => self.index as f32 / (self.chapters.len() - 1) as f32,
        }
    }
    pub(super) fn controls(
        &mut self,
        ui: &mut Ui<'_>,
        prefs: &mut ReaderPrefs,
        width: f32,
        busy: bool,
        effects: &mut Effects,
    ) {
        let t = ui.theme();
        let picture = self.picture();
        let short = ui.window_size().1 < 365.;
        let compact = width < 350.;
        let surface = t.surface.mix(t.muted, 0.58);
        ui.column()
            .absolute()
            .top(0)
            .left(0)
            .w_fill()
            .px(if compact { 6 } else { 12 })
            .py(4)
            .bg(surface.alpha(0.87))
            .children_with_response(|ui| {
                ui.row().w_fill().items_center().children(|ui| {
                    if icon(ui, "返回", Icon::ArrowLeft, busy) {
                        effects.close = true;
                    }
                    if short {
                        ui.text(&self.item.title).w_fill().truncate().font_medium();
                    } else {
                        ui.spacer();
                    }
                    if !picture && icon(ui, "章评", Icon::MessageCircle, busy) {
                        self.open_comments(None);
                    }
                    if self.preview.is_none() && icon(ui, "书签", Icon::Bookmark, busy) {
                        self.open_book(BookTab::Marks, effects);
                    }
                    let more = ui
                        .button("更多")
                        .icon(Icon::More)
                        .icon_only()
                        .tooltip("更多")
                        .ghost()
                        .large()
                        .response();
                    self.tools.more_open = ui
                        .dropdown_menu(&more)
                        .children(|ui| {
                            if ui.menu_item("作品信息").icon(Icon::Info).clicked() {
                                self.open_book(BookTab::Info, effects);
                            }
                            if self.preview.is_none()
                                && !matches!(self.chapters[self.index].section, Section::Pages(..))
                                && ui
                                    .menu_item("笔记")
                                    .icon(Icon::Edit)
                                    .disabled(busy)
                                    .clicked()
                            {
                                self.open_book(BookTab::Notes, effects);
                            }
                            if ui
                                .menu_item(if self.fullscreen {
                                    "退出全屏"
                                } else {
                                    "全屏"
                                })
                                .icon(if self.fullscreen {
                                    Icon::Shrink
                                } else {
                                    Icon::Expand
                                })
                                .clicked()
                            {
                                self.fullscreen = !self.fullscreen;
                                ui.set_fullscreen(self.fullscreen);
                            }
                            if ui
                                .menu_item("夜间模式")
                                .icon(Icon::Moon)
                                .checked(prefs.paper == 2)
                                .clicked()
                            {
                                prefs.paper = if prefs.paper == 2 { 4 } else { 2 };
                            }
                            if ui.menu_item("复制章节名").icon(Icon::FileText).clicked() {
                                ui.copy_text(&self.chapters[self.index].title);
                                ui.toast("已复制");
                            }
                        })
                        .is_some();
                });
                if !short {
                    let (_, summary) = ui
                        .column()
                        .w_fill()
                        .px(4)
                        .pb(8)
                        .gap(10)
                        .children_with_response(|ui| {
                            ui.text(&self.item.title)
                                .w_fill()
                                .truncate()
                                .font_medium()
                                .text_size(16);
                            ui.text(&self.chapters[self.index].title)
                                .w_fill()
                                .truncate()
                                .text_size(13)
                                .muted();
                        });
                    if summary.clicked() {
                        self.open_book(BookTab::Info, effects);
                    }
                }
            });
        let inset = if compact { 8. } else { 16. };
        ui.column()
            .absolute()
            .bottom(if prefs.footer { 28 } else { 8 })
            .left(inset)
            .w(width - inset * 2.)
            .rounded(10)
            .bg(surface)
            .border(1, t.border)
            .px(if compact { 4 } else { 10 })
            .py(8)
            .gap(8)
            .children_with_response(|ui| {
                if prefs.progress_bar {
                    ui.row().w_fill().gap(6).items_center().children(|ui| {
                        let prev = self.jump_by(false);
                        let after = self.jump_by(true);
                        if icon(
                            ui,
                            if picture { "上一页" } else { "上一章" },
                            Icon::ArrowLeft,
                            busy || prev.is_none(),
                        ) {
                            effects.jump = prev;
                        }
                        let mut pos = self.tools.seek.unwrap_or_else(|| self.seek_fraction());
                        let seek = ui
                            .slider(&mut pos, 0.0..=1.0)
                            .aria_label("阅读进度")
                            .w_fill()
                            .disabled(busy || !self.can_seek())
                            .response();

                        if seek.changed() {
                            self.tools.seek = Some(pos);
                        }
                        if (seek.released() || seek.changed() && !seek.pressed())
                            && let Some(value) = self.tools.seek.take()
                        {
                            let position = self.seek_position(value);
                            let within_chapter = self.chapters.len() == 1;
                            if within_chapter
                                || position.index != self.index
                                || position.num != self.num
                            {
                                effects.jump = Some(position);
                            }
                        }
                        if icon(
                            ui,
                            if picture { "下一页" } else { "下一章" },
                            Icon::ArrowRight,
                            busy || after.is_none(),
                        ) {
                            effects.jump = after;
                        }
                    });
                    if let Some(value) = self.tools.seek {
                        let pos = self.seek_position(value);
                        let title =
                            if matches!(self.chapters[pos.index].section, Section::Pages(..)) {
                                format!("第 {} 页", pos.num)
                            } else if self.chapters.len() == 1 {
                                format!("{:.0}%", value * 100.)
                            } else {
                                self.chapters[pos.index].title.clone()
                            };
                        ui.column()
                            .absolute()
                            .bottom(118)
                            .left(0)
                            .w_fill()
                            .px(16)
                            .py(8)
                            .rounded(6)
                            .bg(surface)
                            .children(|ui| {
                                ui.text(title).text_size(13).w_fill().truncate();
                            });
                    }
                }
                ui.row()
                    .w_fill()
                    .items_center()
                    .justify_between()
                    .children(|ui| {
                        if self.item.kind == crate::native::client::Kind::Comic {
                            let mode = if prefs.continuous {
                                "条漫"
                            } else if prefs.rtl {
                                "右翻"
                            } else {
                                "左翻"
                            };
                            if ui
                                .button(mode)
                                .ghost()
                                .tooltip("切换翻页方向或连续条漫")
                                .clicked()
                            {
                                if prefs.continuous {
                                    prefs.continuous = false;
                                    prefs.rtl = false;
                                } else if prefs.rtl {
                                    prefs.continuous = true;
                                    prefs.rtl = false;
                                    prefs.spread = false;
                                    prefs.zoom = 1.;
                                    prefs.fit = false;
                                } else {
                                    prefs.rtl = true;
                                }
                            }
                        } else if icon(
                            ui,
                            if picture {
                                "搜索目录"
                            } else {
                                "搜索正文"
                            },
                            Icon::Search,
                            busy,
                        ) {
                            if picture {
                                self.open_book(BookTab::Contents, effects);
                            } else {
                                self.panel = Panel::Search;
                            }
                        }
                        if icon(ui, "自动翻页", Icon::Play, busy) {
                            self.panel = Panel::Auto;
                        }
                        if icon(ui, "目录", Icon::List, busy) {
                            self.open_book(BookTab::Contents, effects);
                        }
                        if picture && prefs.continuous {
                            if icon(
                                ui,
                                "下一话",
                                Icon::SkipForward,
                                busy || self.index + 1 >= self.chapters.len(),
                            ) {
                                effects.jump = Some(Position::at(self.index + 1, 1));
                            }
                        } else if picture {
                            if icon(
                                ui,
                                if prefs.fit {
                                    "适应宽度"
                                } else {
                                    "适应高度"
                                },
                                if prefs.fit {
                                    Icon::Shrink
                                } else {
                                    Icon::Expand
                                },
                                false,
                            ) {
                                prefs.fit = !prefs.fit;
                            }
                        } else if icon(
                            ui,
                            if self.speech.active {
                                "停止朗读"
                            } else {
                                "朗读"
                            },
                            if self.speech.active {
                                Icon::VolumeOff
                            } else {
                                Icon::VolumeHigh
                            },
                            busy,
                        ) {
                            if self.speech.active {
                                self.speech.stop();
                            } else {
                                self.panel = Panel::Speech;
                            }
                        }
                        if icon(ui, "阅读设置", Icon::Settings, false) {
                            self.panel = Panel::Style;
                            self.tools.style = StyleTab::General;
                        }
                    });
            });
    }
}
