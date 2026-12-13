//! A shared domain selector and four primary destinations.
use super::*;

pub(super) const RAIL: f32 = 80.;
fn shelf_title(kind: Kind) -> &'static str {
    match kind {
        Kind::Book => "书架",
        Kind::Comic => "漫画",
        Kind::Music => "音乐",
        Kind::Video => "视频",
    }
}

use super::style::button_target;
// Keep the touch target larger than the visible action background.
pub(super) fn toolbar_icon(ui: &mut Ui<'_>, name: &str, icon: Icon) -> cpui::Response {
    let t = ui.theme();
    let hit = ui
        .column()
        .size(48, 48)
        .center()
        .rounded(6)
        .hover(|s| s.bg(t.muted))
        .children(|ui| {
            ui.column()
                .size(36, 36)
                .rounded(6)
                .center()
                .bg(t.surface)
                .children(|ui| {
                    if icon == Icon::More {
                        ui.column().gap(3).children(|ui| {
                            for _ in 0..3 {
                                ui.row()
                                    .size(4, 4)
                                    .rounded(2)
                                    .bg(t.foreground)
                                    .children(|_| {});
                            }
                        });
                    } else {
                        ui.icon(icon).size(20);
                    }
                });
            button_target(ui, name, 48.)
        });
    ui.tooltip(&hit, name);
    hit
}

pub(in crate::native) fn domain(kind: Kind) -> (&'static str, Icon) {
    match kind {
        Kind::Book => ("书籍", Icon::Bookmark),
        Kind::Comic => ("漫画", Icon::Image),
        Kind::Music => ("音乐", Icon::Headphones),
        Kind::Video => ("视频", Icon::Film),
    }
}
fn collection(kind: Kind) -> &'static str {
    match kind {
        Kind::Book => "书架管理",
        Kind::Comic => "管理漫画架",
        Kind::Music => "管理歌单",
        Kind::Video => "管理片单",
    }
}
fn back_button(ui: &mut Ui<'_>) -> bool {
    toolbar_icon(ui, "返回", Icon::ArrowLeft).clicked()
}

impl Library {
    fn destinations(&self) -> [(Tab, &'static str, Icon); 4] {
        [
            (Tab::Home, "首页", Icon::Home),
            (Tab::Library, shelf_title(self.kind()), Icon::Layers),
            (Tab::Discover, "发现", Icon::Compass),
            (Tab::Settings, "我的", Icon::User),
        ]
    }
    fn active_tab(&self) -> Tab {
        match self.tab {
            Tab::Import | Tab::Favorites => Tab::Library,
            other => other,
        }
    }
    pub(super) fn bottom_bar(&mut self, ui: &mut Ui<'_>) {
        let t = ui.theme();
        let viewport = ui.window_size().0;
        let capsule = !self.style.flat_navigation;
        let width = if capsule {
            (viewport - 32.).clamp(200., 456.)
        } else {
            viewport
        };
        let cell = width / self.destinations().len() as f32;
        let show = self.style.nav_labels != 2;
        let bar_height = if show {
            68.0_f32.max(48. + t.font_size * 1.35)
        } else {
            56.
        };
        let target = self
            .destinations()
            .iter()
            .position(|(tab, ..)| *tab == self.active_tab())
            .unwrap_or(1) as f32;
        let offset = if self.reduce_motion || t.motion == 0. {
            target
        } else {
            ui.animate_with("navigation-position", target, cpui::Motion::new(0.18))
        };
        let pill = (cell - 8.).clamp(38., 60.);
        ui.column()
            .w_fill()
            .items_center()
            .py(if capsule { 8 } else { 0 })
            .children(|ui| {
                let bar = ui.stack().w(width).h(bar_height).bg(t.surface);
                let bar = if capsule {
                    bar.rounded_full()
                        .overflow_hidden()
                        .border(1, t.border)
                        .shadow(6, 2, t.foreground.alpha(0.09))
                } else {
                    bar
                };
                bar.children(|ui| {
                    if capsule {
                        ui.row()
                            .absolute()
                            .top(if show { 7. } else { 10. })
                            .left(cell * (offset + 0.5) - pill / 2.)
                            .size(pill, 36)
                            .rounded_full()
                            .bg(t.secondary)
                            .children(|_| {});
                    }
                    ui.row()
                        .w_fill()
                        .h(bar_height)
                        .items_center()
                        .children(|ui| self.navigation(ui, true));
                });
            });
    }
    pub(super) fn navigation(&mut self, ui: &mut Ui<'_>, compact: bool) {
        let t = ui.theme();
        let short = !compact && ui.window_size().1 < 480.;
        if !compact && !short {
            ui.image(&self.logo).size(32, 32).alt("XMedia");
        }
        let active_tab = self.active_tab();
        let mut chosen = None;
        for (tab, label, icon) in self.destinations() {
            let active = active_tab == tab;
            let show = match self.style.nav_labels {
                1 => active,
                2 => false,
                _ => true,
            };
            let tint = if active { t.accent } else { t.muted_foreground };
            let mut tile = ui
                .column()
                .w_fill()
                .items_center()
                .rounded(if compact && !self.style.flat_navigation {
                    28
                } else {
                    6
                })
                .gap(2);
            tile = if compact {
                tile.h_fill()
                    .pt(if self.style.nav_labels == 2 { 10 } else { 7 })
            } else {
                tile.h(62).center()
            };
            let (button, hit) = tile
                .hover(|s| s.bg(t.accent.alpha(0.06)))
                .children_with_response(|ui| {
                    let mut slot = ui.row().size(52, 36).center();
                    if !compact && active {
                        slot = slot.rounded(6).bg(t.secondary);
                    }
                    slot.children(|ui| {
                        ui.icon(icon).size(22).text_color(tint);
                    });
                    if show {
                        ui.text(label).text_size(12).font_medium().text_color(tint);
                    }
                    let name = if active {
                        format!("{label}，已选中")
                    } else {
                        label.into()
                    };
                    button_target(ui, &name, if compact { 56. } else { 60. })
                });
            ui.tooltip(&hit, label);
            if (button.clicked() || hit.clicked())
                && !self.busy
                && (!active
                    || self.nested()
                    || self.searching
                    || self.sort != 0
                    || self.group_filter)
            {
                chosen = Some(tab);
            }
        }
        if let Some(tab) = chosen {
            self.navigate(ui, tab);
        }
    }
    fn title(&self) -> &str {
        if self.detail.is_some() {
            return "作品详情";
        }
        if self.selection.active {
            if self.selection.cache_only {
                return "选择离线作品";
            }
            if self.selection.management {
                return collection(self.kind());
            }
            return "选择模式";
        }
        if self.collections.active {
            return collection(self.kind());
        }
        match self.tab {
            Tab::Home => "首页",
            Tab::Import => "添加本地",
            Tab::Discover if self.explore.manage => self.explore.management_title(),
            Tab::Discover => "发现",
            Tab::Settings if self.settings == SettingsPage::Online => {
                self.explore.management_title()
            }
            Tab::Favorites => "收藏",
            Tab::Settings if self.manage.active => match self.kind() {
                Kind::Book => "书籍管理",
                Kind::Comic => "漫画管理",
                Kind::Music => "音乐管理",
                Kind::Video => "视频管理",
            },
            Tab::Settings => self.settings.title(),
            Tab::Library => shelf_title(self.kind()),
        }
    }
    fn domain_picker(&mut self, ui: &mut Ui<'_>) {
        let current = self.kind();
        let t = ui.theme();
        let anchor = ui
            .row()
            .h(48)
            .pr(10)
            .gap(5)
            .items_center()
            .rounded(6)
            .hover(|s| s.bg(t.muted))
            .children(|ui| {
                ui.text(domain(current).0).font_semibold().text_size(21);
                ui.icon(Icon::ChevronDown)
                    .size(17)
                    .text_color(t.muted_foreground);
                button_target(ui, &format!("切换媒体类型，{}", domain(current).0), 48.)
            });
        ui.tooltip(&anchor, "切换媒体类型");
        let menu = ui.dropdown_menu(&anchor).children(|ui| {
            for kind in KINDS {
                let (name, icon) = domain(kind);
                if ui
                    .menu_item(name)
                    .icon(icon)
                    .checked(current == kind)
                    .disabled(self.busy)
                    .clicked()
                    && kind != current
                {
                    self.select_kind(ui, kind);
                }
            }
        });
        self.menu_open |= menu.is_some();
    }
    fn actions(&mut self, ui: &mut Ui<'_>) {
        let kind = self.kind();
        let trigger = toolbar_icon(ui, "更多选项", Icon::More);
        let menu = ui.dropdown_menu(&trigger).children(|ui| {
            if self.tab == Tab::Library
                && ui
                    .menu_item("远程媒体源")
                    .icon(Icon::Globe)
                    .disabled(self.busy)
                    .clicked()
            {
                self.go(Tab::Settings);
                self.open_settings(ui, SettingsPage::Sources);
            }
            if self.source == "本机媒体库"
                && ui
                    .menu_item("添加本地")
                    .icon(Icon::Plus)
                    .disabled(self.busy)
                    .clicked()
            {
                self.go(Tab::Import);
            }
            if ui
                .menu_item("更新目录")
                .icon(Icon::Refresh)
                .disabled(self.busy)
                .clicked()
            {
                self.send(ui, Task::Refresh);
            }
            if ui.menu_item("布局设置").icon(Icon::Table).clicked() {
                ui.open_dialog("shelf-layout");
            }
            if self.tab == Tab::Library {
                if ui
                    .menu_item("分组管理")
                    .icon(Icon::Folders)
                    .disabled(self.busy)
                    .clicked()
                {
                    self.send(ui, Task::Collection(kind, collections::Action::List));
                }
                if ui
                    .menu_item("选择模式")
                    .icon(Icon::Check)
                    .disabled(self.busy)
                    .clicked()
                {
                    self.selection.active = true;
                }
                if ui
                    .menu_item(collection(kind))
                    .icon(Icon::Folders)
                    .disabled(self.busy)
                    .clicked()
                {
                    self.selection.active = true;
                    self.selection.management = true;
                }
                if ui
                    .menu_item("我的收藏")
                    .icon(Icon::Heart)
                    .disabled(self.busy)
                    .clicked()
                {
                    self.navigate(ui, Tab::Favorites);
                }
                if kind == Kind::Music
                    && ui
                        .menu_item("恢复播放队列")
                        .icon(Icon::ListOrdered)
                        .disabled(self.busy)
                        .clicked()
                {
                    self.send(ui, Task::RestoreQueue);
                }
            }
            let has_groups = self
                .items
                .iter()
                .any(|item| item.kind == kind && !item.group.is_empty());
            if has_groups && ui.menu_item(group_name(kind)).icon(Icon::Filter).clicked() {
                self.group_filter = true;
            }
            ui.menu_separator();
            if ui.menu_item("导出清单").icon(Icon::Download).clicked() {
                self.copy_list(ui);
            }
            if ui
                .menu_item("从剪贴板导入清单")
                .icon(Icon::FileText)
                .disabled(self.busy)
                .clicked()
            {
                self.paste_list(ui);
            }
            ui.submenu("排序与历史").icon(Icon::Sort).children(|ui| {
                for (i, name) in ["最近入库", "标题排序", "历史记录"].into_iter().enumerate()
                {
                    if ui.menu_item(name).checked(self.sort == i as u8).clicked() {
                        self.sort = i as u8;
                        self.page = 0;
                    }
                }
            });
        });
        self.menu_open |= menu.is_some();
    }
    fn search(&mut self, ui: &mut Ui<'_>) {
        let mut t = ui.theme().with_radius(6);
        t.control_height = 48.;
        t.border = t.surface;
        ui.with_theme(t, |ui| {
            let hint = match self.kind() {
                Kind::Book => "搜索书名或作者",
                Kind::Comic => "搜索漫画",
                Kind::Music => "搜索歌曲、歌手或专辑",
                Kind::Video => "搜索影片或剧集",
            };
            let response = ui
                .text_input(&mut self.query)
                .autofocus()
                .icon(Icon::Search)
                .placeholder(hint)
                .w_fill()
                .response();
            if response.changed() {
                self.page = 0;
            }
            if response.submitted()
                && let Err(e) = self.journal.search(&self.query)
            {
                self.error = e.to_string();
            }
        });
        if !self.query.is_empty()
            && ui
                .button("清空")
                .icon(Icon::Close)
                .ghost()
                .icon_only()
                .tooltip("清空搜索")
                .clicked()
        {
            self.query.clear();
            self.page = 0;
        }
    }
    pub(super) fn header(&mut self, ui: &mut Ui<'_>) {
        let nested = self.nested();
        let shelf = self.tab == Tab::Library && !nested;
        let search = shelf && self.searching;
        let title = self.title().to_owned();
        ui.row().w_fill().h(56).items_center().children(|ui| {
            if search || nested {
                if back_button(ui) {
                    if search {
                        ui.clear_focus();
                        self.close_search();
                    } else {
                        self.up(ui);
                    }
                }
                if search && self.searching {
                    self.search(ui);
                    let trigger = toolbar_icon(ui, "搜索设置", Icon::Filter);
                    self.menu_open |= ui
                        .dropdown_menu(&trigger)
                        .children(|ui| {
                            if ui
                                .menu_item("精确匹配标题或作者")
                                .checked(self.exact_search)
                                .clicked()
                            {
                                self.exact_search = !self.exact_search;
                                self.page = 0;
                            }
                            if ui.menu_item("列表显示").checked(self.style.list).clicked() {
                                self.style.list = !self.style.list;
                                self.page = 0;
                                if let Err(e) = self.style.persist(&self.data) {
                                    self.error = e.to_string();
                                }
                            }
                        })
                        .is_some();
                }
                if !search
                    && (self.tab == Tab::Discover || self.settings == SettingsPage::Online)
                    && self.explore.plugin_open()
                {
                    self.explore.plugin_header(ui, self.kind(), &self.worker);
                } else if !search {
                    ui.text(&title)
                        .text_size(19)
                        .font_medium()
                        .w_fill()
                        .truncate();
                }
                return;
            }
            self.domain_picker(ui);
            ui.spacer();
            if shelf {
                if toolbar_icon(ui, "搜索", Icon::Search).clicked() {
                    self.searching = true;
                }
                self.actions(ui);
            } else if self.tab == Tab::Home {
                if toolbar_icon(ui, "首页模块", Icon::Settings).clicked() {
                    ui.open_dialog("modules");
                }
                let trigger = toolbar_icon(ui, "更多选项", Icon::More);
                let menu = ui.dropdown_menu(&trigger).children(|ui| {
                    if ui.menu_item("使用记录").icon(Icon::History).clicked() {
                        self.navigate(ui, Tab::Library);
                        self.sort = 2;
                    }
                    if ui.menu_item("我的收藏").icon(Icon::Heart).clicked() {
                        self.navigate(ui, Tab::Favorites);
                    }
                });
                self.menu_open |= menu.is_some();
            } else if self.tab == Tab::Discover {
                if toolbar_icon(ui, "在线源管理", Icon::Settings).clicked() && !self.busy {
                    self.explore.cancel();
                    self.explore.manage = true;
                }
            } else if self.tab == Tab::Settings {
                let icon = if ui.theme().is_dark() {
                    Icon::Sun
                } else {
                    Icon::Moon
                };
                if toolbar_icon(ui, "切换主题", icon).clicked() {
                    self.style.toggle(ui, &self.data);
                }
            }
        });
        if !shelf {
            return;
        }
        self.layout_options(ui);
        if self.group_filter {
            let kind = self.kind();
            let mut groups: Vec<_> = self
                .items
                .iter()
                .filter(|i| i.kind == kind && !i.group.is_empty())
                .map(|i| i.group.clone())
                .collect();
            groups.sort();
            groups.dedup();
            let mut options = vec![(String::new(), group_name(kind).to_owned())];
            options.extend(groups.into_iter().map(|s| (s.clone(), s)));
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                if ui.combobox(&mut self.group, &options).w_fill().changed() {
                    self.page = 0;
                }
                if ui
                    .button("取消筛选")
                    .icon(Icon::Close)
                    .icon_only()
                    .tooltip("取消筛选")
                    .ghost()
                    .clicked()
                {
                    self.clear_group();
                }
            });
        }
        if self.sort != 0
            && ui
                .button(match self.sort {
                    2 => "历史记录",
                    3 => "最近使用",
                    _ => "标题排序",
                })
                .icon_end(Icon::Close)
                .small()
                .clicked()
        {
            self.sort = 0;
            self.page = 0;
        }
    }
    pub(super) fn clear_group(&mut self) {
        self.group_filter = false;
        self.group.clear();
        self.page = 0;
    }
    pub(super) fn close_search(&mut self) {
        self.query.clear();
        self.searching = false;
        self.exact_search = false;
        self.page = 0;
    }
}
fn group_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Music => "按专辑筛选",
        Kind::Video => "按剧集筛选",
        _ => "按系列筛选",
    }
}
