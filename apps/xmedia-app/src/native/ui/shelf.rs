use super::*;

// The illustrations are used only when the library has no embedded artwork.
pub(super) struct Artwork {
    previous: std::collections::HashMap<String, Bitmap>,
    hide_badges: bool,
    posters: [std::sync::OnceLock<Bitmap>; 12],
}
impl Artwork {
    pub fn new() -> Self {
        Self {
            posters: Default::default(),
            previous: Default::default(),
            hide_badges: false,
        }
    }
    // Hold at most one page of thumbnails while refreshing the same account.
    // This also covers a round trip through an empty media library.
    pub(super) fn remember(&mut self, items: &[Item]) {
        if items.is_empty() {
            return;
        }
        self.previous = items
            .iter()
            .filter_map(|item| {
                let cover = item.cover.as_ref()?;
                let image = cover.bitmap.get()?.as_ref()?;
                Some((cover.path.clone(), image.clone()))
            })
            .take(36)
            .collect();
    }
    pub(super) fn decoded(&self, items: &[Item]) -> Vec<(String, u64)> {
        let mut rows = vec![];
        let mut seen = std::collections::HashSet::new();
        for item in items {
            if let Some(cover) = &item.cover
                && let Some(bitmap) = cover.bitmap.get().and_then(Option::as_ref)
                && seen.insert(bitmap.rgba().as_ptr())
            {
                rows.push((item.title.clone(), bitmap.rgba().len() as u64));
            }
        }
        let mut previous = 0;
        for bitmap in self.previous.values() {
            if seen.insert(bitmap.rgba().as_ptr()) {
                previous += bitmap.rgba().len() as u64;
            }
        }
        if previous > 0 {
            rows.push(("近期浏览的封面".into(), previous));
        }
        rows
    }
    pub(super) fn clear(&mut self) {
        self.previous.clear();
    }
    pub(super) fn cover<'a>(&'a self, item: &'a Item) -> &'a Bitmap {
        if let Some(real) = item.cover.as_ref().and_then(|c| c.bitmap.get()?.as_ref()) {
            return real;
        }
        if let Some(cover) = &item.cover
            && cover.bitmap.get().is_none()
            && let Some(image) = self.previous.get(&cover.path)
        {
            return image;
        }
        let slot = item.id.as_u128() as usize % self.posters.len();
        self.posters[slot].get_or_init(|| {
            macro_rules! image {
                ($name:literal) => {
                    include_bytes!(concat!("../../../assets/art/", $name, ".webp")).as_slice()
                };
            }
            let files = [
                image!("coast"),
                image!("groove"),
                image!("rail"),
                image!("bay"),
                image!("arches"),
                image!("air"),
                image!("ridge"),
                image!("skyline"),
                image!("woods"),
                image!("tape"),
                image!("winter"),
                image!("mist"),
            ];
            Bitmap::from_webp(files[slot]).expect("packaged artwork")
        })
    }
    pub(super) fn draw(&self, ui: &mut Ui<'_>, item: &Item, width: f32, height: f32, recent: bool) {
        // A pending real cover should never flash the illustration for a different work.
        let pending = item.cover.as_ref().is_some_and(|cover| {
            cover.bitmap.get().is_none() && !self.previous.contains_key(&cover.path)
        });
        let tint = ui.theme().muted;
        ui.stack()
            .size(width, height)
            .rounded(4)
            .bg(tint)
            .overflow_hidden()
            .shadow(4, 1, Color::hex(0x211a29).alpha(0.10))
            .children(|ui| {
                if !pending {
                    let bitmap = self.cover(item);
                    let (w, h) = bitmap.size();
                    let scale = (width / w as f32).max(height / h as f32);
                    let (iw, ih) = (scale * w as f32, scale * h as f32);
                    ui.column()
                        .absolute()
                        .left((width - iw) / 2.)
                        .top((height - ih) / 2.)
                        .size(iw, ih)
                        .children(|ui| {
                            ui.image(bitmap).size(iw, ih).alt(&item.title);
                        });
                }
                if recent && !self.hide_badges {
                    ui.row()
                        .absolute()
                        .left(4)
                        .bottom(4)
                        .items_center()
                        .px(5)
                        .h(20)
                        .rounded(4)
                        .bg(Color::hex(0x16141e).alpha(0.76))
                        .children(|ui| {
                            ui.text(match item.kind {
                                Kind::Book | Kind::Comic => "继续阅读",
                                Kind::Music => "继续收听",
                                Kind::Video => "继续观看",
                            })
                            .text_size(11)
                            .font_medium()
                            .text_color(Color::hex(0xffffff));
                        });
                }
                if item.favorite && !self.hide_badges && !recent && width > 76. {
                    ui.column()
                        .absolute()
                        .top(4)
                        .right(4)
                        .size(20, 20)
                        .center()
                        .rounded(4)
                        .bg(Color::hex(0xffedee))
                        .children(|ui| {
                            ui.icon(Icon::Heart)
                                .size(15)
                                .text_color(Color::hex(0xb52e55));
                        });
                }
            });
    }
}

#[derive(Clone, Copy)]
struct Grid {
    cols: usize,
    gap: f32,
    width: f32,
}
impl Grid {
    fn for_width(width: f32, list: bool) -> Self {
        // Legado uses an 8 dp grid gap and 4 dp insets on both cover edges.
        // The outer 16 dp screen margin already includes the outside inset.
        let gap = 8. + 2. * 4.;
        let cols = if list {
            if width >= 885. { 2 } else { 1 }
        } else if width < 302. {
            2
        } else if width < 475. {
            3
        } else if width < 620. {
            4
        } else {
            (((width + gap) / 148.).floor() as usize).clamp(4, 10)
        };
        Self {
            cols,
            gap,
            width: ((width + gap) / cols as f32 - gap).floor(),
        }
    }
}

pub(super) enum Action {
    Open,
    Resume,
    Detail,
    Star,
    Enqueue,
    Cache,
}
fn menu(ui: &mut Ui<'_>, item: &Item) -> Option<Action> {
    let mut action = None;

    if matches!(item.kind, Kind::Book | Kind::Comic)
        && ui.menu_item("查看目录").icon(Icon::List).clicked()
    {
        action = Some(Action::Open);
    }
    if ui.menu_item("作品详情与编辑").icon(Icon::Info).clicked() {
        action = Some(Action::Detail);
    }
    if ui
        .menu_item(if item.favorite {
            "取消收藏"
        } else {
            "加入收藏"
        })
        .icon(Icon::Heart)
        .clicked()
    {
        action = Some(Action::Star);
    }
    if item.kind == Kind::Music && ui.menu_item("加入播放队列").icon(Icon::List).clicked() {
        action = Some(Action::Enqueue);
    }
    if item.online && ui.menu_item("离线缓存").icon(Icon::Download).clicked() {
        action = Some(Action::Cache);
    }
    action
}
fn resume_label(item: &Item) -> String {
    if let Some((chapter, n)) = item.resume {
        if chapter.is_some() {
            format!("第 {n} 页")
        } else if item.format == "pdf" {
            format!("第 {} 页", n + 1)
        } else {
            format!("第 {} 章", n + 1)
        }
    } else if item.position > 0 {
        format!("已播放 {}:{:02}", item.position / 60, item.position % 60)
    } else {
        item.detail.clone()
    }
}
impl Library {
    fn empty(&mut self, ui: &mut Ui<'_>) {
        if !self.started || self.loaded_kind.is_none() && self.busy {
            return;
        }
        let local = self.source == "本机媒体库";
        let searching = !self.query.trim().is_empty();
        let (icon, message) = if searching {
            (Icon::Search, "没有匹配的作品")
        } else if self.sort == 2 {
            (Icon::ListOrdered, "暂无历史记录")
        } else if self.tab == Tab::Favorites {
            (Icon::Heart, "长按或右键点击作品即可收藏")
        } else if !self.group.is_empty() {
            (Icon::Filter, "该分类下暂无作品")
        } else {
            (
                shell::domain(self.kind()).1,
                match self.kind() {
                    Kind::Book => "暂无书籍",
                    Kind::Comic => "暂无漫画",
                    Kind::Music => "暂无音乐",
                    Kind::Video => "暂无视频",
                },
            )
        };
        let top = if self.searching {
            16.
        } else {
            empty_top(ui.window_size().1)
        };
        let t = ui.theme();
        ui.column()
            .w_fill()
            .items_center()
            .pt(top)
            .gap(12)
            .children(|ui| {
                ui.icon(icon).size(32).text_color(t.muted_foreground);
                ui.text(message)
                    .text_size(15)
                    .w_fill()
                    .text_align(cpui::Align::Center);
                if searching {
                    if ui.button("清空搜索").ghost().clicked() {
                        self.close_search();
                    }
                } else if self.tab == Tab::Library && self.sort != 2 && self.group.is_empty() {
                    if local {
                        let vertical = ui.window_size().0 < 20. * t.font_size;
                        let actions = if vertical { ui.column() } else { ui.row() };
                        actions.gap(8).items_center().children(|ui| {
                            if ui.button("导入文件").icon(Icon::Plus).primary().clicked()
                                && !self.busy
                            {
                                self.go(Tab::Import);
                            }
                            if ui.button("连接服务器").ghost().clicked() && !self.busy {
                                self.go(Tab::Settings);
                                self.settings = SettingsPage::Server;
                            }
                        });
                    } else if ui
                        .button("刷新")
                        .icon(Icon::Refresh)
                        .disabled(self.busy)
                        .clicked()
                    {
                        self.send(ui, Task::Refresh);
                    }
                }
            });
    }
    pub(super) fn request_cover(&self, ui: &Ui<'_>, item: &Item) {
        if let Some(cover) = &item.cover
            && cover.requested.set(()).is_ok()
        {
            let _ = self
                .worker
                .commands
                .send((Command::Cover(std::sync::Arc::downgrade(cover)), ui.waker()));
        }
    }
    pub(super) fn open_item(&mut self, ui: &mut Ui<'_>, item: Item, action: Action) {
        if self.busy {
            return;
        }
        match action {
            Action::Open | Action::Resume => {
                if self.searching
                    && let Err(e) = self.journal.search(&self.query)
                {
                    self.error = e.to_string();
                }
                self.deck.save(&self.worker, &ui.waker(), false);
                self.deck.prepare(&item, &self.items);
                self.open_toc =
                    matches!(action, Action::Open) && matches!(item.kind, Kind::Book | Kind::Comic);
                self.send(ui, Task::Open(item));
            }
            Action::Detail => self.send(ui, Task::Detail(Box::new(detail::Request::Open(item)))),
            Action::Star => self.send(ui, Task::Favorite(item)),
            Action::Enqueue => {
                self.deck.enqueue(item);
                ui.toast("已加入播放队列").success();
            }
            Action::Cache => self.send(
                ui,
                Task::Online(
                    item.kind,
                    Box::new(explore::Action::Cache(item.id.to_string())),
                ),
            ),
        }
    }
    pub(super) fn visible_items(&self) -> Vec<&Item> {
        let query = self.query.trim().to_lowercase();
        let mut rows: Vec<_> = self
            .items
            .iter()
            .filter(|item| {
                item.kind == self.kind()
                    && (self.tab != Tab::Favorites || item.favorite)
                    && (self.group.is_empty() || item.group == self.group)
                    && (self.sort != 2 || item.last_active.is_some() || !item.history.is_empty())
                    && (query.is_empty()
                        || if self.exact_search {
                            item.title.to_lowercase() == query
                                || item.detail.to_lowercase() == query
                        } else {
                            item.title.to_lowercase().contains(&query)
                                || item.detail.to_lowercase().contains(&query)
                                || item.group.to_lowercase().contains(&query)
                        })
            })
            .collect();
        if self.sort == 1 {
            rows.sort_by(|a, b| a.title.cmp(&b.title));
        } else if matches!(self.sort, 2 | 3) {
            rows.sort_by(|a, b| (b.last_active, &b.history).cmp(&(a.last_active, &a.history)));
        }
        if self.style.reverse {
            rows.reverse();
        }
        rows
    }
    pub(super) fn shelf(&mut self, ui: &mut Ui<'_>, width: f32) {
        if self.searching
            && !self.query.trim().is_empty()
            && ui
                .button("搜索当前类型的在线源")
                .icon(Icon::Globe)
                .ghost()
                .disabled(self.busy)
                .clicked()
        {
            ui.clear_focus();
            if let Err(e) = self.journal.search(&self.query) {
                self.error = e.to_string();
                return;
            }
            self.load_sources(ui, self.kind(), Destination::OnlineSearch);
        }
        self.art.hide_badges = self.style.hide_badges;
        let mut matches = self.visible_items();
        if self.searching && self.query.trim().is_empty() {
            if !self.journal.searches.is_empty() {
                let mut clear = false;
                ui.row().w_fill().items_center().children(|ui| {
                    ui.text("搜索历史").font_medium();
                    ui.spacer();
                    clear = ui.button("清空").ghost().clicked();
                });
                if clear {
                    self.journal.searches.clear();
                    if let Err(e) = self.journal.save() {
                        self.error = e.to_string();
                    }
                    return;
                }
                for term in self.journal.searches.iter().take(6) {
                    if ui.button(term).icon(Icon::History).ghost().clicked() {
                        self.query = term.clone();
                        return;
                    }
                }
            }
            matches.retain(|i| i.last_active.is_some() || !i.history.is_empty());
            matches.sort_by(|a, b| (b.last_active, &b.history).cmp(&(a.last_active, &a.history)));
            ui.row().items_center().gap(10).pt(12).children(|ui| {
                ui.icon(Icon::ListOrdered).size(20);
                ui.text("最近浏览").font_medium().text_size(16);
            });
            if matches.is_empty() {
                ui.text("暂无浏览记录")
                    .muted()
                    .w_fill()
                    .text_align(cpui::Align::Center);
            }
            let mut selected = None;
            let ui_color = ui.theme().surface;
            for item in matches.into_iter().take(5) {
                let (_, hit) = ui
                    .row()
                    .w_fill()
                    .items_center()
                    .h(48)
                    .gap(12)
                    .rounded(4)
                    .hover(|s| s.bg(ui_color))
                    .children_with_response(|ui| {
                        ui.text(&item.title).w_fill().truncate();
                        ui.icon(Icon::ChevronRight).size(18);
                    });
                if hit.clicked() {
                    selected = Some(item.clone());
                }
            }
            if let Some(item) = selected {
                self.open_item(ui, item, Action::Resume);
            }
            return;
        }
        if matches.is_empty() {
            self.empty(ui);
            return;
        }
        let mut choice = None;
        let mut menu_open = false;
        // Pin a single item in place of a separate, duplicated continue section.
        let recent = if self.tab == Tab::Library
            && !self.searching
            && self.query.is_empty()
            && self.sort == 0
            && self.group.is_empty()
        {
            matches
                .iter()
                .enumerate()
                .filter(|(_, i)| {
                    i.resume.is_some()
                        || i.position > 0
                        || i.kind == Kind::Music
                            && (i.last_active.is_some() || !i.history.is_empty())
                })
                .max_by_key(|(_, item)| (item.last_active, &item.history))
                .map(|(idx, _)| idx)
        } else {
            None
        };
        if let Some(i) = recent {
            matches[..=i].rotate_right(1);
        }
        let list = self.style.list;
        // Give the covers another two pixels of breathing room inside the
        // content edge on portrait displays, matching the reference shelf.
        let inset = if !list && ui.window_size().0 < 720. {
            2.
        } else {
            0.
        };
        let available = width - 2. * inset;
        let mut g = Grid::for_width(available, list);
        if !list && self.style.columns > 0 {
            let max = ((available + g.gap) / (70. + g.gap)).floor() as usize;
            g.cols = self.style.columns.clamp(2, max.clamp(2, 6));
            g.width = ((available + g.gap) / g.cols as f32 - g.gap).floor();
        }
        let per_page = g.cols * (36 / g.cols);
        let pages = matches.len().div_ceil(per_page);
        let page = self.page.min(pages.saturating_sub(1));
        let start = page * per_page;
        let rows = &matches[start..matches.len().min(start + per_page)];
        ui.column()
            .w_fill()
            .px(inset)
            .gap(if list { 8 } else { 16 })
            .children(|ui| {
                for row in rows.chunks(g.cols) {
                    ui.row().gap(g.gap).items_start().children(|ui| {
                        for &item in row {
                            self.request_cover(ui, item);
                            let t = ui.theme();
                            ui.key((item.id, self.menu_generation), |ui| {
                                let is_recent =
                                    recent.is_some() && page == 0 && matches[0].id == item.id;
                                let mut action = None;
                                let size = g.width;
                                let layout = if list {
                                    ui.row().items_center().gap(8).p(4).rounded(8).bg(t.surface)
                                } else {
                                    ui.column().gap(4).rounded(4)
                                };
                                let (_, hit) = layout
                                    .w(size)
                                    .hover(|s| s.bg(t.accent.alpha(0.06)))
                                    .children_with_response(|ui| {
                                        let aspect = match item.kind {
                                            Kind::Music => 1.,
                                            Kind::Video => 9. / 16.,
                                            _ => 1.4,
                                        };
                                        if !list {
                                            self.art.draw(ui, item, size, size * aspect, is_recent);
                                            ui.text(&item.title)
                                                .text_align(cpui::Align::Center)
                                                .w_fill()
                                                .line_clamp(if self.style.two_lines {
                                                    2
                                                } else {
                                                    1
                                                })
                                                .text_size(13);
                                            return;
                                        }
                                        let cover_width =
                                            if item.kind == Kind::Video { 96. } else { 76. };
                                        self.art.draw(
                                            ui,
                                            item,
                                            cover_width,
                                            cover_width * aspect,
                                            false,
                                        );
                                        ui.row().w_fill().items_center().children(|ui| {
                                            ui.column().w_fill().gap(3).children(|ui| {
                                                ui.text(&item.title)
                                                    .text_size(16)
                                                    .font_semibold()
                                                    .w_fill()
                                                    .truncate();
                                                if !item.detail.is_empty() {
                                                    ui.text(&item.detail)
                                                        .text_size(13)
                                                        .w_fill()
                                                        .muted()
                                                        .truncate();
                                                }
                                                if is_recent {
                                                    ui.text(resume_label(item))
                                                        .text_color(t.accent)
                                                        .text_size(12)
                                                        .w_fill()
                                                        .truncate();
                                                } else if !item.group.is_empty() {
                                                    ui.text(&item.group)
                                                        .text_size(12)
                                                        .muted()
                                                        .w_fill()
                                                        .truncate();
                                                }
                                            });
                                            let trigger =
                                                shell::toolbar_icon(ui, "作品选项", Icon::More);
                                            let popup = ui
                                                .dropdown_menu(&trigger)
                                                .children(|ui| menu(ui, item));
                                            menu_open |= popup.is_some();
                                            action = popup.flatten();
                                        });
                                    });
                                let context = ui.context_menu(&hit).children(|ui| menu(ui, item));
                                menu_open |= context.is_some();
                                if let Some(action) = action.or(context.flatten()) {
                                    choice = Some((item.clone(), action));
                                } else if hit.clicked() {
                                    choice = Some((item.clone(), Action::Resume));
                                }
                            });
                        }
                    });
                }
            });
        self.page = page;
        self.menu_open |= menu_open;
        if let Some((item, action)) = choice {
            self.open_item(ui, item, action);
        }
        if pages > 1 {
            ui.row()
                .w_fill()
                .justify_between()
                .items_center()
                .children(|ui| {
                    if ui.button("上一页").disabled(self.page == 0).clicked() {
                        self.page = self.page.saturating_sub(1);
                    }
                    ui.text(format!("{} / {pages}", self.page + 1));
                    if ui
                        .button("下一页")
                        .disabled(self.page + 1 >= pages)
                        .clicked()
                    {
                        self.page += 1;
                    }
                });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grid_fits_compact_and_wide_windows() {
        for width in 260..=2100 {
            for list in [true, false] {
                let g = Grid::for_width(width as f32, list);
                let used = g.width * g.cols as f32 + g.gap * (g.cols - 1) as f32;
                assert!(used <= width as f32);
                assert!(g.width >= 90.);
            }
        }
    }
}
