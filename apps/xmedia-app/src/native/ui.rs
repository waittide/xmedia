mod cache;
mod home;
mod marks;
mod organize;
mod settings;
mod setup;
mod shelf;
mod shell;
use super::{
    client::{KINDS, Kind},
    *,
};
use cpui::{App, IconName as Icon, Ui};
use settings::SettingsPage;
pub(super) use shell::domain;
use std::time::Duration;

pub(super) fn empty_top(height: f32) -> f32 {
    ((height - 360.) * 0.42).clamp(12., 320.)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
enum Tab {
    Home,
    #[default]
    Library,
    Discover,
    Favorites,
    Settings,
    Import,
}
// A route that needs data stays off screen until its worker response arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Destination {
    Tab(Tab),
    Settings(SettingsPage),
    Reader,
    OnlineSearch,
}
use super::reading::{Reader, ReaderPrefs};
#[derive(Default)]
struct Login {
    url: String,
    user: String,
    password: String,
}

pub(super) struct Library {
    #[cfg(target_os = "android")]
    android: cpui::AndroidApp,
    worker: Worker,
    waker: Option<Waker>,
    started: bool,
    journal: home::Journal,
    marks: marks::Marks,
    selection: organize::Selection,
    rules: rules::Rules,
    storage: setup::Storage,
    fonts: style::Fonts,
    settings_parent: SettingsPage,
    settings_query: String,
    busy: bool,
    busy_since: Duration,
    pending: Option<Destination>,
    error: String,
    source: String,
    items: Vec<Item>,
    tab: Tab,
    query: String,
    page: usize,
    reader: Option<Reader>,
    prefs: ReaderPrefs,
    session: session::Session,
    deck: playback::Playback,
    collections: collections::Collections,
    explore: explore::Explore,
    market: explore::market::Market,
    cache: cache::Cache,
    downloads: std::collections::HashMap<Kind, Pending<String>>,
    source_task: Option<Pending<Update>>,
    group: String,
    sort: u8,
    login: Login,
    manage: manage::Manage,
    detail: Option<Box<detail::Detail>>,
    connections: connections::Connections,
    import_path: String,
    data: PathBuf,
    style: style::Style,
    logo: Bitmap,
    art: shelf::Artwork,
    settings: SettingsPage,
    loaded_kind: Option<Kind>,
    group_filter: bool,
    menu_open: bool,
    reduce_motion: bool,
    menu_generation: u64,
    searching: bool,
    exact_search: bool,
    open_toc: bool,
}

impl Library {
    pub(super) fn new(
        data: PathBuf,
        #[cfg(target_os = "android")] android: cpui::AndroidApp,
    ) -> Self {
        let style = style::Style::load(&data);
        #[cfg(target_os = "android")]
        let reduce_motion = picker::reduce_motion(&android).unwrap_or_default();
        #[cfg(target_os = "ios")]
        let reduce_motion = picker::reduce_motion();
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let reduce_motion = false;
        let storage = setup::Storage::load(
            &data,
            #[cfg(target_os = "android")]
            &android,
        );
        Self {
            worker: Worker::start(
                data.clone(),
                #[cfg(target_os = "android")]
                android.clone(),
            ),
            #[cfg(target_os = "android")]
            android,
            waker: None,
            started: false,
            storage,
            fonts: Default::default(),
            settings_parent: SettingsPage::Index,
            settings_query: String::new(),
            marks: Default::default(),
            selection: Default::default(),
            rules: rules::Rules::load(&home::state_path(
                &data,
                "本机媒体库",
                style.last_kind.unwrap_or(Kind::Book),
                "rules",
            )),
            journal: home::Journal::load(
                &data,
                "本机媒体库",
                style.last_kind.unwrap_or(Kind::Book),
            ),
            busy: false,
            busy_since: Duration::ZERO,
            pending: None,
            error: String::new(),
            source: "本机媒体库".into(),
            items: vec![],
            tab: Tab::Library,
            query: String::new(),
            page: 0,
            reader: None,
            prefs: ReaderPrefs::load(&data),
            session: Default::default(),
            deck: Default::default(),
            collections: Default::default(),
            explore: Default::default(),
            market: Default::default(),
            cache: Default::default(),
            downloads: Default::default(),
            source_task: None,
            group: String::new(),
            sort: 0,
            login: Login::default(),
            manage: Default::default(),
            detail: None,
            connections: Default::default(),
            import_path: String::new(),
            data,
            logo: style.logo(),
            style,
            art: shelf::Artwork::new(),
            settings: SettingsPage::Index,
            loaded_kind: None,
            group_filter: false,
            menu_open: false,
            reduce_motion,
            menu_generation: 0,
            searching: false,
            exact_search: false,
            open_toc: false,
        }
    }
    fn kind(&self) -> Kind {
        self.style.last_kind.unwrap_or(Kind::Book)
    }
    fn remember_kind(&mut self, kind: Kind) {
        if self.kind() == kind {
            return;
        }
        self.style.last_kind = Some(kind);
        self.scope_changed();
        if let Err(e) = self.style.persist(&self.data) {
            self.error = format!("未能保存媒体类型 · {e}");
        }
    }
    fn select_kind(&mut self, ui: &mut Ui<'_>, kind: Kind) {
        if self.busy || self.kind() == kind {
            return;
        }
        self.open_tab(ui, self.tab, kind);
    }
    fn navigate(&mut self, ui: &mut Ui<'_>, tab: Tab) {
        self.open_tab(ui, tab, self.kind());
    }
    fn open_tab(&mut self, ui: &mut Ui<'_>, tab: Tab, kind: Kind) {
        if self.busy {
            return;
        }
        self.cancel_route();
        let task = match tab {
            Tab::Discover => return self.load_sources(ui, kind, Destination::Tab(tab)),
            Tab::Home | Tab::Library | Tab::Favorites | Tab::Settings
                if self.loaded_kind != Some(kind) =>
            {
                Task::Refresh
            }
            _ => {
                self.go(tab);
                ui.request_repaint();
                return;
            }
        };
        self.send_for(ui, kind, task);
        if self.busy {
            self.pending = Some(Destination::Tab(tab));
        }
    }
    fn cancel_route(&mut self) {
        if self.source_task.take().is_some() {
            self.pending = None;
        }
    }
    fn load_sources(&mut self, ui: &mut Ui<'_>, kind: Kind, destination: Destination) {
        if self.busy {
            return;
        }
        self.error.clear();
        self.pending = Some(destination);
        self.busy_since = ui.elapsed();
        ui.request_repaint_after(Duration::from_millis(180));
        self.source_task = Some(
            self.worker
                .background(ui.waker(), move |client| async move {
                    explore::execute(&client, kind, explore::Action::Sources).await
                }),
        );
    }
    fn send(&mut self, ui: &mut Ui<'_>, task: Task) {
        self.send_for(ui, self.kind(), task);
    }
    fn send_for(&mut self, ui: &mut Ui<'_>, kind: Kind, task: Task) {
        if self.busy {
            return;
        }
        self.error.clear();
        self.cancel_route();
        if matches!(&task, Task::CacheMany(_)) {
            self.start_download(ui, kind, task);
            return;
        }
        let task = if let Task::Online(k, action) = task {
            match *action {
                work @ (explore::Action::Query(..)
                | explore::Action::Read(..)
                | explore::Action::Play(..)
                | explore::Action::Detail(..)) => {
                    self.explore
                        .request(ui, &self.worker, k, work, &self.market);
                    return;
                }
                work @ explore::Action::Cache(_) => {
                    self.start_download(ui, k, Task::Online(k, Box::new(work)));
                    return;
                }
                other => Task::Online(k, Box::new(other)),
            }
        } else {
            task
        };
        if matches!(task, Task::Login(..) | Task::Local) {
            self.deck.save(&self.worker, &ui.waker(), false);
            self.deck.stop(ui);
        }
        self.busy = self
            .worker
            .commands
            .send((Command::Run(kind, task), ui.waker()))
            .is_ok();
        self.busy_since = ui.elapsed();
        ui.request_repaint_after(Duration::from_millis(180));
        if !self.busy {
            self.error = "后台服务已退出".into();
        }
    }
    fn receive(&mut self, ui: &mut Ui<'_>) {
        let update = if let Some(task) = &self.source_task {
            let Some(result) = task.poll() else {
                return;
            };
            self.source_task = None;
            result
        } else {
            if !self.busy {
                return;
            }
            match self.worker.updates.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => Err(anyhow::anyhow!("后台服务已退出")),
                Ok(v) => v,
            }
        };
        self.busy = false;
        let pending = self.pending.take();
        match update {
            Err(e) => {
                self.open_toc = false;
                if let Some(reader) = &mut self.reader {
                    reader.failed();
                }
                self.error = format!("{e:#}");
            }
            Ok(Update::CacheReport(report)) => self.selection.report = report,
            Ok(Update::Storage) => {
                self.storage.saved();
                ui.toast("存储位置已更新").success();
            }
            Ok(Update::Font(file)) => {
                self.style.font = file.to_string_lossy().into_owned();
                self.fonts = Default::default();
                if let Err(e) = self.style.persist(&self.data) {
                    self.error = e.to_string();
                } else {
                    ui.toast("字体已导入，重启应用后生效").success();
                }
            }
            Ok(Update::Detail(view)) => match view {
                detail::ResultView::Item(item) => self.detail = Some(item),
                detail::ResultView::Candidates(rows) => {
                    if let Some(d) = &mut self.detail {
                        d.results = rows;
                        d.preview = Default::default();
                    }
                }
                detail::ResultView::Preview(v) => {
                    if let Some(d) = &mut self.detail {
                        d.preview = v;
                    }
                }
                detail::ResultView::Refresh => self.detail = None,
            },
            Ok(Update::Management(panel, me, data, changed)) => {
                if self.tab == Tab::Home {
                    self.go(Tab::Settings);
                }
                self.settings = SettingsPage::Manage;
                self.manage.update(panel, me, data, changed)
            }
            Ok(Update::Online(k, view)) => {
                if pending == Some(Destination::OnlineSearch) {
                    let query = std::mem::take(&mut self.query);
                    self.go(Tab::Discover);
                    self.explore.apply(*view);
                    if let Some(task) = self.explore.search(k, query) {
                        self.send(ui, task);
                    }
                    return;
                }
                if pending == Some(Destination::Tab(Tab::Discover)) {
                    self.go(Tab::Discover);
                    if k != self.kind() {
                        self.art.remember(&self.items);
                        self.items.clear();
                        self.loaded_kind = None;
                        self.remember_kind(k);
                    }
                }
                if pending == Some(Destination::Settings(SettingsPage::Online)) {
                    self.settings = SettingsPage::Online;
                    self.explore = Default::default();
                    self.explore.manage = true;
                }
                if let explore::View::Stores(repos) = &*view {
                    self.market.stores = Some(repos.clone());
                }
                if (self.tab == Tab::Discover || self.settings == SettingsPage::Online)
                    && self.kind() == k
                {
                    self.explore.apply(*view);
                }
            }
            Ok(Update::Tracked) => {
                self.send(ui, Task::Refresh);
                if self.busy {
                    self.pending = Some(Destination::Tab(Tab::Library));
                }
            }
            Ok(Update::Collection(k, res)) => {
                if self.tab == Tab::Library && self.kind() == k {
                    self.collections.apply(res);
                }
            }
            Ok(Update::Catalog {
                kind,
                source,
                items,
                errors,
            }) => {
                if let Some(Destination::Tab(tab)) = pending {
                    self.go(tab);
                } else if self.source != source
                    || self.tab == Tab::Import
                    || self.kind() != kind
                    || self.tab == Tab::Discover
                {
                    self.go(Tab::Library);
                }
                self.remember_kind(kind);
                self.loaded_kind = Some(kind);
                if self.source != source {
                    self.art.clear();
                    self.deck = Default::default();
                    self.connections = Default::default();
                    self.login.password.clear();
                } else {
                    self.art.remember(&self.items);
                }
                self.explore = Default::default();
                if self.source != source {
                    self.source = source;
                    self.market = Default::default();
                    self.downloads.clear();
                    self.cache = Default::default();
                    self.scope_changed();
                }
                if self.selection.active {
                    self.selection = Default::default();
                }
                self.items = items;
                self.detail = None;
                self.page = 0;
                if !errors.is_empty() {
                    self.error = errors.join("\n");
                }
            }
            Ok(Update::Marks(marks)) => {
                if let Some(r) = self.reader.as_mut() {
                    r.set_marks(marks);
                } else {
                    self.marks.data = marks;
                    self.settings = SettingsPage::Marks;
                }
            }
            Ok(Update::Settings(state, note)) => {
                if let Some(Destination::Settings(page)) = pending {
                    self.settings = page;
                }
                self.connections.update(*state, note);
                if self.tab == Tab::Settings && self.loaded_kind != Some(self.kind()) {
                    self.send(ui, Task::Refresh);
                }
            }
            Ok(Update::Browser(page, items)) => self.connections.browse(page, items),
            Ok(Update::Playing(player)) => self.start_player(player),
            Ok(Update::Queue(items, p)) => {
                self.deck.queue = items;
                self.start_player(*p);
            }
            Ok(Update::Contents(item, chapters)) => {
                let mut reader = Reader::new(item, chapters);
                if reader.item.kind == Kind::Book {
                    reader.rules = self.rules.active();
                    if reader.item.format == "txt" {
                        reader.rules.titles(&mut reader.chapters);
                    }
                }
                let show_toc = std::mem::take(&mut self.open_toc);
                if !show_toc && let Some(task) = reader.start_task(&self.prefs) {
                    self.send(ui, task);
                    if self.busy {
                        self.pending = Some(Destination::Reader);
                    }
                }
                self.reader = Some(reader);
            }
            Ok(Update::Favorite(id, value)) => {
                if let Some(item) = self.items.iter_mut().find(|item| item.id == id) {
                    item.favorite = value;
                }
            }
            Ok(Update::Page(page, index, num, warning)) => {
                if let Some(r) = &mut self.reader {
                    r.loaded(page, index, num);
                    if let Some(message) = warning {
                        self.error = message;
                    } else {
                        let resume = Some(match r.chapters[index].section {
                            Section::Pages(id, _) => (Some(id), num),
                            _ => (None, index as u64),
                        });
                        r.item.resume = resume;
                        if let Some(item) = self.items.iter_mut().find(|item| item.id == r.item.id)
                        {
                            item.resume = resume;
                            item.record_use();
                        }
                    }
                }
            }
        }
    }
    fn start_player(&mut self, player: Player) {
        self.deck.artwork = player
            .media_id
            .and_then(|id| self.items.iter_mut().find(|m| m.id == id))
            .map(|item| {
                item.record_use();
                (self.art.cover(item).clone(), item.detail.clone())
            });
        self.deck.start(player);
    }
    fn nested(&self) -> bool {
        self.detail.is_some()
            || self.selection.active
            || self.collections.active
            || matches!(self.tab, Tab::Import | Tab::Favorites)
            || (self.tab == Tab::Discover && self.explore.nested())
            || (self.tab == Tab::Settings && self.settings != SettingsPage::Index)
    }
    fn up(&mut self, ui: &mut Ui<'_>) {
        self.cancel_route();
        if self.busy {
            return;
        }
        if self.detail.take().is_some() {
            return;
        }
        if self.selection.active {
            self.selection = Default::default();
        } else if self.collections.active {
            self.collections.back();
        } else if self.tab == Tab::Discover
            || (self.settings == SettingsPage::Online
                && (self.explore.plugin_open() || self.explore.direct_account()))
        {
            self.explore.back();
        } else if matches!(self.tab, Tab::Import | Tab::Favorites) {
            self.navigate(ui, Tab::Library);
        } else if self.settings == SettingsPage::Online && self.explore.management_back() {
            ui.clear_focus();
        } else if self.connections.browser.is_some() {
            self.connections.back();
        } else {
            let parent = std::mem::take(&mut self.settings_parent);
            self.settings = if parent == self.settings {
                SettingsPage::Index
            } else {
                parent
            };
            if self.manage.active {
                self.manage = Default::default();
                self.send(ui, Task::Refresh);
            }
        }
    }
    fn go(&mut self, tab: Tab) {
        self.cancel_route();
        if let (Some(reader), Some(wake)) = (&mut self.reader, &self.waker) {
            reader.flush(&self.worker, wake);
        }
        self.selection = Default::default();
        self.tab = tab;
        self.menu_generation = self.menu_generation.wrapping_add(1);
        self.settings = SettingsPage::Index;
        self.settings_parent = SettingsPage::Index;
        self.settings_query.clear();
        self.group_filter = false;
        self.searching = false;
        self.exact_search = false;
        self.open_toc = false;
        self.detail = None;
        self.manage = Default::default();
        self.collections = Default::default();
        self.explore = Default::default();
        if tab == Tab::Settings {
            self.connections.browser = None;
        }
        self.query.clear();
        self.group.clear();
        self.sort = 0;
        self.page = 0;
        self.reader = None;
        self.error.clear();
    }
    fn import(&mut self, ui: &mut Ui<'_>) {
        ui.column().w_fill().gap(12).children(|ui| {
            if ui
                .button("选择文件")
                .icon(Icon::FolderOpen)
                .primary()
                .disabled(self.busy)
                .clicked()
            {
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                ui.show_file_dialog("import", cpui::FileDialog::open_files());
                #[cfg(target_os = "android")]
                if let Err(e) = picker::pick(ui.waker(), &self.android, false) {
                    self.error = e.to_string();
                }
                #[cfg(target_os = "ios")]
                picker::pick(ui.waker(), false);
            }
        });
        ui.text("从路径导入").text_size(14).font_medium();
        ui.text_input(&mut self.import_path)
            .placeholder("输入可访问的文件路径")
            .w_fill();
        if ui
            .button("确认导入")
            .disabled(self.busy || self.import_path.trim().is_empty())
            .clicked()
        {
            let path = std::mem::take(&mut self.import_path);
            ui.clear_focus();
            self.send(ui, Task::Import(vec![path.trim().into()]));
        }
    }
    fn browse(&mut self, ui: &mut Ui<'_>, width: f32) {
        if let Some(detail) = &mut self.detail {
            let cover = self.art.cover(&detail.item).clone();
            if let Some(task) = detail.show(ui, &cover) {
                if let Task::Open(item) = &task {
                    self.deck.prepare(item, &self.items);
                }
                self.send(ui, task);
            }
            return;
        }
        let kind = self.kind();
        if self.tab == Tab::Discover {
            if let Some(task) =
                self.explore
                    .show(ui, kind, width, self.busy, &mut self.market, &self.worker)
            {
                self.send(ui, task);
            }
            return;
        }
        if self.collections.active {
            if let Some(t) = self
                .collections
                .show(ui, kind, &self.items, &mut self.deck.queue)
            {
                self.send(ui, t);
            }
            return;
        }
        if self.selection.active {
            self.select_items(ui);
            return;
        }
        self.shelf(ui, width);
    }
    fn read(&mut self, ui: &mut Ui<'_>, width: f32) {
        let Some(reader) = &mut self.reader else {
            return;
        };
        #[cfg(target_os = "android")]
        reader.speech.attach(&self.android);
        let cover = self.art.cover(&reader.item).clone();
        let (close, task) =
            reader.show(ui, &mut self.prefs, width, self.busy, &self.worker, &cover);
        if self.explore.processing() {
            ui.row()
                .absolute()
                .top(0)
                .right(8)
                .items_center()
                .children(|ui| {
                    ui.spinner();
                    if ui.button("取消加载").ghost().clicked() {
                        self.explore.cancel();
                        reader.failed();
                    }
                });
        } else if task.is_none() {
            reader.preview_idle();
        }
        if let Some(item) = self.items.iter_mut().find(|i| i.id == reader.item.id) {
            item.scroll = reader.item.scroll;
            if reader.page.is_some() {
                item.fraction = match reader.chapters[reader.index].section {
                    Section::Pages(id, cnt) => {
                        item.resume = Some((Some(id), reader.num));
                        Some(reader.num as f32 / cnt.max(1) as f32)
                    }
                    _ => Some((reader.index as f32 + item.scroll) / reader.chapters.len() as f32),
                };
            }
        }
        if close {
            self.explore.cancel();
            ui.set_appearance(self.style.appearance());
            self.reader = None;
        }
        if let Some(t) = task {
            self.send(ui, t);
        }
    }
}
impl Drop for Library {
    fn drop(&mut self) {
        let _ = self.journal.tick(Duration::ZERO, false);
        if let Some(wake) = &self.waker {
            if let Some(reader) = &mut self.reader {
                reader.flush(&self.worker, wake);
            }
            self.deck.save(&self.worker, wake, false);
            let (ack, done) = mpsc::channel();
            if self
                .worker
                .commands
                .send((Command::Flush(ack), wake.clone()))
                .is_ok()
            {
                let _ = done.recv_timeout(Duration::from_secs(2));
            }
        }
    }
}
impl App for Library {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            picker::register(ui.waker());
            if let Some(result) = picker::take_folder() {
                match result {
                    Ok(path) => {
                        self.storage.picked(path);
                        self.error.clear();
                        ui.clear_focus();
                    }
                    Err(e) => self.error = e,
                }
            }
        }
        if self.waker.is_none() {
            self.waker = Some(ui.waker());
        }
        if !self.started {
            if !self.storage.complete {
                self.welcome(ui);
                return;
            }
            self.started = true;
            self.send(ui, Task::Refresh);
        }
        #[cfg(target_os = "android")]
        if let Ok(mut target) = picker::BACK_TARGET.lock() {
            *target = (self.source_task.is_some()
                || self.menu_open
                || self.deck.expanded
                || self.reader.is_some()
                || self.detail.is_some()
                || self.collections.active
                || self.selection.active
                || ui.is_dialog_open("shelf-layout")
                || self.tab != Tab::Library
                || self.group_filter
                || self.sort != 0
                || self.searching
                || !self.query.is_empty())
            .then(|| ui.waker());
        }
        let had_menu = std::mem::take(&mut self.menu_open);
        if !self.deck.expanded && self.reader.is_none() && !self.busy && super::back(ui) {
            if self.source_task.is_some() {
                self.cancel_route();
            } else if let Some(sheet) = ["shelf-layout", "goal", "modules"]
                .into_iter()
                .find(|id| ui.is_dialog_open(*id))
            {
                ui.close_dialog(sheet);
            } else if had_menu {
                // CPUI owns popup state by trigger ID. Rotate only the menu keys to
                // dismiss a popup without moving the scroll position or leaving the tab.
                self.menu_generation = self.menu_generation.wrapping_add(1);
            } else if self.tab == Tab::Discover && self.explore.leave_plugin() {
                ui.clear_focus();
            } else if self.nested() {
                self.up(ui);
            } else if self.searching || !self.query.is_empty() {
                self.close_search();
            } else if self.group_filter {
                self.clear_group();
            } else if self.sort != 0 {
                self.sort = 0;
                self.page = 0;
            } else {
                self.navigate(ui, Tab::Library);
            }
        }
        self.receive(ui);
        let k = self.kind();
        if let Some(player) = self.explore.poll(ui, &mut self.market, k) {
            self.start_player(player);
        }
        if let Some((page, detail)) = self.explore.take_chapter() {
            let result = if let Some(reader) = self.reader.as_mut() {
                reader.plugin_page(page)
            } else {
                Reader::from_plugin(k, detail.clone()).and_then(|mut reader| {
                    if k == Kind::Book {
                        reader.rules = self.rules.active();
                    }
                    reader.plugin_page(page)?;
                    self.reader = Some(reader);
                    Ok(())
                })
            };
            if let Err(e) = result {
                ui.toast(e.to_string()).danger();
            }
        }
        self.market.poll(ui, self.kind(), &mut self.explore);
        self.poll_downloads(ui);
        if !self.busy && !self.nested() && !self.deck.expanded && self.reader.is_none() && !had_menu
        {
            if self.tab == Tab::Library && ui.shortcut_pressed(cpui::Shortcut::command('f')) {
                self.searching = true;
            }
            if !self.searching {
                for (key, tab) in [
                    ('1', Tab::Home),
                    ('2', Tab::Library),
                    ('3', Tab::Discover),
                    ('4', Tab::Settings),
                ] {
                    if ui.shortcut_pressed(cpui::Shortcut::command(key)) {
                        self.navigate(ui, tab);
                        break;
                    }
                }
            }
        }
        let active = if let Some(r) = &self.reader {
            r.page.is_some() && r.item.kind == self.kind() && ui.window_focused()
        } else {
            self.deck.player.as_ref().is_some_and(|p| {
                p.ready
                    && !p.paused
                    && ((p.video() && self.kind() == Kind::Video)
                        || (!p.video() && self.kind() == Kind::Music))
            })
        };
        if active {
            ui.request_repaint_after(Duration::from_secs(5));
        }
        if let Err(e) = self.journal.tick(ui.elapsed(), active) {
            self.error = e.to_string();
        }
        if let Some(player) = self.deck.player.as_ref()
            && player.ready
            && player.video()
            && let Some(id) = player.media_id
            && let Some(item) = self.items.iter_mut().find(|i| i.id == id)
        {
            item.position = self.deck.position;
            if self.deck.duration != 0 {
                item.fraction =
                    Some((self.deck.position as f32 / self.deck.duration as f32).min(1.));
            }
        }
        self.deck.poll_metadata(ui, &self.worker);
        self.session.update(
            self.deck.player.as_ref(),
            ui.waker(),
            self.deck.position,
            self.deck.duration,
            #[cfg(target_os = "android")]
            &self.android,
        );
        // Let the import complete before showing any storage notice. Changing
        // from the import form to the shelf clears the previous screen's error.
        if !self.busy {
            while let Ok(note) = self.worker.notices.try_recv() {
                self.error = note;
            }
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if !self.busy
            && let Some(result) = picker::take()
        {
            match result {
                Ok(picker::Pick::Media(path)) => self.send(ui, Task::Picked(path)),
                Ok(picker::Pick::Font(path)) => self.send(ui, Task::ImportFont(path, true)),
                Err(e) => self.error = e,
            }
        }
        if !self.busy
            && let Some(file) = ui
                .file_dialog_result("font")
                .and_then(|v| v.first())
                .cloned()
        {
            self.send(ui, Task::ImportFont(file, false));
        }
        let files = ui
            .file_dialog_result("import")
            .unwrap_or_else(|| ui.dropped_files());
        if !files.is_empty() {
            self.send(ui, Task::Import(files.to_vec()));
        }
        let (w, h) = ui.window_size();
        if self.deck.expanded && self.deck.active() {
            let mut action = Ok(None);
            let video = self.deck.player.as_ref().is_some_and(|p| p.video());
            let controls = if video { theme(true) } else { ui.theme() };
            ui.with_theme(controls, |ui| {
                ui.column()
                    .fill()
                    .bg(controls.background)
                    .p(14)
                    .gap(8)
                    .children(|ui| {
                        if !self.error.is_empty() {
                            ui.text(&self.error).w_fill();
                        }
                        action = self.deck.show(ui, &self.worker, self.busy);
                    })
            });
            match action {
                Ok(Some(task)) => self.send(ui, task),
                Err(error) => {
                    self.error = error;
                    self.deck.stop(ui);
                }
                _ => (),
            }
            return;
        }
        let compact = w < style::RAIL_START || h < 380.;
        let show_bottom = compact
            && (!self.nested()
                || (self.tab == Tab::Discover
                    && self.explore.plugin_open()
                    && self.explore.plugin_landing()))
            && !self.searching;
        let reading = self.reader.is_some() && self.pending != Some(Destination::Reader);
        let rail = if compact || reading { 0. } else { shell::RAIL };
        let pad = if reading {
            if compact { 0. } else { 24. }
        } else if compact {
            16.
        } else {
            24.
        };
        let max_width = if reading {
            if self
                .reader
                .as_ref()
                .is_some_and(|r| matches!(r.page, Some(Page::Image(_) | Page::Spread(..))))
            {
                1440.
            } else {
                800.
            }
        } else if matches!(self.tab, Tab::Settings | Tab::Home)
            || self.tab == Tab::Import
            || self.detail.is_some()
            || self.tab == Tab::Discover
            || self.collections.active
        {
            760.
        } else {
            1480.
        };
        let width = (w - rail - pad * 2.).min(max_width).max(180.);
        let t = ui.theme();
        let comic = self
            .reader
            .as_ref()
            .is_some_and(|r| r.item.kind == Kind::Comic && r.page.is_some());
        if reading && self.reader.as_ref().is_some_and(|r| r.page.is_some()) {
            // CPUI chooses Android system bar icons from the window appearance.
            ui.set_appearance(if comic {
                cpui::Appearance::Dark
            } else {
                self.prefs.appearance(self.style.appearance())
            });
        }
        let paper = if comic {
            cpui::Color::hex(0x101114)
        } else if self.reader.as_ref().is_some_and(|r| r.page.is_some()) {
            self.prefs.colors(ui).0
        } else {
            t.background
        };
        // Extend only the background into the system bars. Text and controls stay inset.
        if reading && cfg!(any(target_os = "android", target_os = "ios")) {
            ui.column()
                .absolute()
                .left(-100)
                .top(-100)
                .size(w + 200., h + 200.)
                .bg(paper)
                .children(|_| {});
        }
        ui.row()
            .fill()
            .bg(if reading { paper } else { t.background })
            .children(|ui| {
                if rail > 0. {
                    let gap = if ui.window_size().1 < 590. { 4 } else { 14 };
                    ui.column()
                        .w(rail)
                        .h_fill()
                        .items_center()
                        .px(8)
                        .py(20)
                        .gap(gap)
                        .bg(t.surface)
                        .children(|ui| self.navigation(ui, false));
                }
                ui.column().fill().items_center().children(|ui| {
                    // Only content is inset. The scroll viewport spans the entire
                    // area after the rail, so the native thumb stays on the window edge.
                    let frame = ui.column().fill().items_center();
                    frame.pt(0).pb(if compact { 0 } else { 12 }).children(|ui| {
                        if !reading {
                            ui.key(
                                (self.menu_generation, self.tab, self.kind(), self.settings),
                                |ui| ui.column().w(width).children(|ui| self.header(ui)),
                            );
                        }
                        // Overlay slow requests without changing the layout or scroll identity.
                        if (self.busy || self.source_task.is_some())
                            && ui.elapsed().saturating_sub(self.busy_since)
                                >= Duration::from_millis(180)
                        {
                            ui.column()
                                .absolute()
                                .top(0)
                                .left(0)
                                .w_fill()
                                .children(|ui| {
                                    ui.progress(None).w_fill();
                                });
                            ui.request_repaint_after(Duration::from_millis(80));
                        }
                        if !self.error.is_empty() {
                            ui.row()
                                .w(width)
                                .p(8)
                                .rounded(6)
                                .items_center()
                                .bg(t.danger.alpha(0.08))
                                .children(|ui| {
                                    ui.text(&self.error)
                                        .w_fill()
                                        .line_clamp(3)
                                        .text_color(t.danger);
                                    if ui
                                        .button("关闭")
                                        .icon(Icon::Close)
                                        .icon_only()
                                        .tooltip("关闭")
                                        .ghost()
                                        .clicked()
                                    {
                                        self.error.clear();
                                    }
                                });
                        }
                        if reading {
                            let mut reader_theme = self.style.colors(paper.r < 0.45);
                            if self.reduce_motion {
                                reader_theme.motion = 0.;
                            }
                            reader_theme.background = paper;
                            reader_theme.surface = paper.mix(reader_theme.surface, 0.76);
                            reader_theme.muted = paper.mix(reader_theme.muted, 0.8);
                            if self.prefs.green_paper() && paper.r > 0.45 {
                                reader_theme = reader_theme.with_accent(cpui::Color::hex(0x365d40));
                                reader_theme.surface = cpui::Color::hex(0xebefe7);
                                reader_theme.muted = cpui::Color::hex(0xd8e2d6);
                                reader_theme.secondary = cpui::Color::hex(0xd3e8d3);
                                reader_theme.secondary_foreground = cpui::Color::hex(0x1d3825);
                            }
                            if self.reader.as_ref().is_some_and(|r| r.page.is_some()) {
                                ui.with_theme(reader_theme, |ui| self.read(ui, width));
                            } else {
                                self.read(ui, width);
                            }
                        } else {
                            ui.key(
                                (
                                    self.tab,
                                    self.kind(),
                                    self.settings,
                                    self.explore.active,
                                    (
                                        self.explore.depth(),
                                        self.explore.management_key(),
                                        self.explore.view_key(),
                                    ),
                                    self.detail.is_some(),
                                    self.page,
                                    self.sort,
                                    self.connections.browser.is_some(),
                                    self.manage.active,
                                    (self.collections.active, self.selection.active),
                                    self.style.list,
                                ),
                                |ui| {
                                    ui.scroll().fill().items_center().children(|ui| {
                                        ui.column()
                                            .w(width)
                                            .gap(
                                                if self.tab == Tab::Settings
                                                    && !matches!(
                                                        self.settings,
                                                        SettingsPage::Index | SettingsPage::Online
                                                    )
                                                {
                                                    style::ROW_GAP
                                                } else if compact {
                                                    12
                                                } else {
                                                    16
                                                },
                                            )
                                            .pt(if compact { 8 } else { 12 })
                                            .pb(20)
                                            .children(|ui| match self.tab {
                                                Tab::Settings => self.settings_page(ui, width),
                                                Tab::Home => self.home(ui, width),
                                                Tab::Import => self.import(ui),
                                                _ => self.browse(ui, width),
                                            });
                                    });
                                },
                            );
                        }
                        if self.deck.active() {
                            ui.column()
                                .w(width)
                                .p(6)
                                .rounded(6)
                                .bg(t.muted)
                                .children(|ui| match self.deck.show(ui, &self.worker, self.busy) {
                                    Ok(Some(task)) => self.send(ui, task),
                                    Err(error) => {
                                        self.error = error;
                                        self.deck.stop(ui);
                                    }
                                    _ => (),
                                });
                        }
                    });
                    if show_bottom && !reading {
                        self.bottom_bar(ui);
                    }
                });
            });
        if self.menu_open != had_menu {
            ui.request_repaint();
        }
    }
}

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::*;
    // Keep worker completion under test control. The real worker can finish between
    // the press and release passes, masking the frame rendered while data is pending.
    fn controlled_worker(
        app: &mut Library,
    ) -> (
        mpsc::Receiver<(Command, Waker)>,
        mpsc::Sender<anyhow::Result<Update>>,
    ) {
        let (commands, requests) = mpsc::channel();
        let (responses, updates) = mpsc::channel();
        app.worker.commands = commands;
        app.worker.updates = updates;
        (requests, responses)
    }
    fn tap(
        context: &mut cpui::Context,
        target: &mut cpui::Offscreen,
        app: &mut Library,
        x: f32,
        y: f32,
    ) {
        for down in [true, false] {
            context.input.pointer = Some((x, y));
            context.input.down = down;
            context.input.pressed = down;
            context.input.released = !down;
            context.frame(target, app);
        }
        context.frame(target, app);
    }
    #[test]
    fn setup_precedes_library_and_resize_preserves_navigation() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = Library::new(dir.path().to_owned());
        let mut ctx = cpui::Context::new(theme(false));
        let mut target = cpui::Offscreen::new(390., 844., 1.).unwrap();
        let (commands, _) = controlled_worker(&mut app);
        ctx.frame(&mut target, &mut app);
        assert!(!app.started && commands.try_recv().is_err());
        if let Some(out) = std::env::var_os("XMEDIA_PREVIEWS") {
            let mut bytes = b"P6\n390 844\n255\n".to_vec();
            for p in &target.snapshot().pixels {
                bytes.extend_from_slice(&p.to_be_bytes()[1..]);
            }
            std::fs::write(PathBuf::from(out).join("xmedia-setup.ppm"), bytes).unwrap();
        }
        app.started = true;
        app.loaded_kind = Some(Kind::Book);
        app.settings_query = "外观".into();
        app.tab = Tab::Settings;
        app.settings = SettingsPage::Config;
        ctx.set_system_text_scale(1.35);
        for (w, h) in [
            (390., 844.),
            (720., 1024.),
            (719., 800.),
            (1024., 768.),
            (320., 440.),
        ] {
            let mut target = cpui::Offscreen::new(w, h, 1.).unwrap();
            ctx.frame(&mut target, &mut app);
            assert_eq!(app.settings, SettingsPage::Config);
            assert_eq!(app.settings_query, "外观");
            assert!(commands.try_recv().is_err());
        }
    }
    #[test]
    fn navigation_waits_for_sources_without_replacing_or_shifting_the_shelf() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = Library::new(dir.path().to_owned());
        app.started = true;
        app.loaded_kind = Some(Kind::Book);
        let (requests, _responses) = controlled_worker(&mut app);
        let mut context = cpui::Context::new(theme(false));
        let mut target = cpui::Offscreen::new(390., 844., 1.).unwrap();
        context.frame(&mut target, &mut app);
        let before = target.snapshot().pixels.to_vec();
        tap(&mut context, &mut target, &mut app, 243., 800.);
        assert!(matches!(
            requests.try_recv(),
            Ok((Command::Background(_), _))
        ));
        assert!(!app.busy);
        let (responses, rx) = mpsc::channel();
        app.source_task = Some(Pending(rx));
        assert_eq!(app.pending, Some(Destination::Tab(Tab::Discover)));
        assert_eq!(app.tab, Tab::Library);
        let content = 390 * 64..390 * 765;
        assert!(before[content.clone()] == target.snapshot().pixels[content]);
        responses
            .send(Ok(Update::Online(
                Kind::Book,
                Box::new(explore::View::Sources(serde_json::json!([]), String::new())),
            )))
            .unwrap();
        context.frame(&mut target, &mut app);
        assert_eq!(app.tab, Tab::Discover);
        assert!(app.explore.active && app.pending.is_none());
        tap(&mut context, &mut target, &mut app, 338., 800.);
        assert_eq!(app.tab, Tab::Settings);
        assert!(!app.busy);
        assert!(requests.try_recv().is_err());
        tap(&mut context, &mut target, &mut app, 98., 230.);
        assert!(matches!(
            requests.try_recv(),
            Ok((Command::Background(_), _))
        ));
        assert!(!app.busy);
        let (responses, rx) = mpsc::channel();
        app.source_task = Some(Pending(rx));
        assert_eq!(
            app.pending,
            Some(Destination::Settings(SettingsPage::Online))
        );
        assert_eq!(app.settings, SettingsPage::Index);
        responses.send(Err(anyhow::anyhow!("test error"))).unwrap();
        context.frame(&mut target, &mut app);
        assert_eq!(app.settings, SettingsPage::Index);
        assert!(app.error.contains("test error"));
    }
    #[test]
    fn leaving_discovery_drops_late_replies_without_blocking_tabs() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = Library::new(dir.path().to_owned());
        app.started = true;
        app.loaded_kind = Some(Kind::Book);
        let (requests, _responses) = controlled_worker(&mut app);
        let mut ctx = cpui::Context::new(theme(false));
        let mut target = cpui::Offscreen::new(390., 844., 1.).unwrap();
        ctx.frame(&mut target, &mut app);
        tap(&mut ctx, &mut target, &mut app, 245., 804.);
        let waiting = requests.try_recv().unwrap();
        assert!(matches!(waiting.0, Command::Background(_)));
        let (tx, rx) = mpsc::channel();
        app.source_task = Some(Pending(rx));
        tap(&mut ctx, &mut target, &mut app, 340., 804.);
        assert_eq!(app.tab, Tab::Settings);
        assert!(app.pending.is_none() && !app.busy);
        assert!(tx.send(Err(anyhow::anyhow!("late reply"))).is_err());
        app.go(Tab::Discover);
        app.explore.apply(explore::View::Sources(
            serde_json::json!([{"id":"one","enabled":true,"has_home":true,"name":"Demo"}]),
            String::new(),
        ));
        for _ in 0..2 {
            ctx.frame(&mut target, &mut app);
        }
        tap(&mut ctx, &mut target, &mut app, 100., 145.);
        let loading = requests.try_recv().unwrap();
        assert!(matches!(loading.0, Command::Background(_)));
        assert!(app.explore.processing() && !app.busy);
        tap(&mut ctx, &mut target, &mut app, 340., 804.);
        assert_eq!(app.tab, Tab::Settings);
        assert!(!app.explore.processing() && !app.busy);
    }
    #[test]
    fn catalog_load_is_deduplicated_and_does_not_capture_navigation() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = Library::new(dir.path().to_owned());
        app.started = true;
        app.loaded_kind = Some(Kind::Book);
        let (requests, _responses) = controlled_worker(&mut app);
        let mut ctx = cpui::Context::new(theme(false));
        let mut target = cpui::Offscreen::new(390., 844., 1.).unwrap();
        app.go(Tab::Discover);
        app.explore.manage = true;
        app.explore
            .apply(explore::View::Sources(serde_json::json!([]), String::new()));
        app.market.stores = Some(vec!["https://example.org/index.json".into()]);
        ctx.frame(&mut target, &mut app);
        tap(&mut ctx, &mut target, &mut app, 300., 86.);
        tap(&mut ctx, &mut target, &mut app, 100., 205.);
        assert!(app.market.loading_any(Kind::Book) && !app.busy);
        let pending = requests.try_recv().unwrap();
        assert!(matches!(pending.0, Command::Background(_)));
        tap(&mut ctx, &mut target, &mut app, 33., 27.);
        tap(&mut ctx, &mut target, &mut app, 100., 205.);
        assert!(requests.try_recv().is_err());
        tap(&mut ctx, &mut target, &mut app, 33., 27.);
        tap(&mut ctx, &mut target, &mut app, 33., 27.);
        tap(&mut ctx, &mut target, &mut app, 340., 801.);
        assert_eq!(app.tab, Tab::Settings);
        assert!(!app.busy);
        drop(pending);
        ctx.frame(&mut target, &mut app);
        assert_eq!(app.tab, Tab::Settings);
    }
    #[test]
    fn cache_layout_scales_and_keeps_account_context() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = Library::new(dir.path().to_owned());
        app.started = true;
        app.loaded_kind = Some(Kind::Book);
        app.go(Tab::Settings);
        app.settings = SettingsPage::Cache;
        let mut ctx = cpui::Context::new(theme(false));
        for (w, h) in [
            (320, 440),
            (360, 800),
            (390, 844),
            (430, 932),
            (719, 800),
            (720, 1024),
            (768, 1024),
            (1024, 768),
            (1280, 720),
            (1440, 900),
            (1920, 1080),
        ] {
            ctx.set_system_text_scale(if w == 360 { 1.35 } else { 1. });
            let mut target = cpui::Offscreen::new(w as f32, h as f32, 1.).unwrap();
            ctx.frame(&mut target, &mut app);
            ctx.frame(&mut target, &mut app);
            assert!(app.nested() && !app.busy);
            assert_eq!(app.settings, SettingsPage::Cache);
            if let Some(out) = std::env::var_os("XMEDIA_PREVIEWS") {
                let mut bytes = format!("P6\n{w} {h}\n255\n").into_bytes();
                for p in &target.snapshot().pixels {
                    bytes.extend_from_slice(&p.to_be_bytes()[1..]);
                }
                std::fs::write(PathBuf::from(out).join(format!("cache-{w}.ppm")), bytes).unwrap();
            }
        }
    }
    #[test]
    fn management_keeps_navigation_context_and_scales() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = Library::new(dir.path().into());
        app.started = true;
        app.loaded_kind = Some(Kind::Book);
        let (_requests, _responses) = controlled_worker(&mut app);
        let mut ctx = cpui::Context::new(theme(false));
        let mut window = cpui::Offscreen::new(390., 844., 1.).unwrap();
        app.go(Tab::Discover);
        app.explore.apply(explore::View::Sources(serde_json::json!([
            {"id":"a","enabled":true,"name":"中文维基文库","group_name":"公版 · 古籍名著","version":"1.0.0"},
            {"id":"b","enabled":false,"name":"Standard Ebooks","group_name":"公版 · 英文名著","version":"1.0.0"}]),String::new()));
        ctx.frame(&mut window, &mut app);
        tap(&mut ctx, &mut window, &mut app, 302., 28.);
        assert!(!app.nested());
        assert_eq!(app.tab, Tab::Discover);
        tap(&mut ctx, &mut window, &mut app, 350., 28.);
        assert!(app.explore.manage);
        for (w, h) in [
            (320, 440),
            (360, 800),
            (390, 844),
            (430, 932),
            (719, 800),
            (720, 1024),
            (768, 1024),
            (1024, 768),
            (1280, 720),
            (1440, 900),
            (1920, 1080),
        ] {
            ctx.set_system_text_scale(if w == 360 { 1.35 } else { 1. });
            let mut target = cpui::Offscreen::new(w as f32, h as f32, 1.).unwrap();
            ctx.frame(&mut target, &mut app);
            ctx.frame(&mut target, &mut app);
            assert!(app.explore.manage && app.nested());
            if let Some(out) = std::env::var_os("XMEDIA_PREVIEWS") {
                let mut bytes = format!("P6\n{w} {h}\n255\n").into_bytes();
                for p in &target.snapshot().pixels {
                    bytes.extend_from_slice(&p.to_be_bytes()[1..]);
                }
                std::fs::write(PathBuf::from(out).join(format!("plugins-{w}.ppm")), bytes).unwrap();
            }
        }
        app.explore.back();
        assert_eq!(app.tab, Tab::Discover);
        assert!(!app.nested());
    }
    #[test]
    fn capsule_wraps_outer_bar_and_flat_mode_reaches_the_window_edges() {
        let temp = tempfile::tempdir().unwrap();
        let mut app = Library::new(temp.path().into());
        app.started = true;
        app.loaded_kind = Some(Kind::Book);
        app.reduce_motion = true;
        let mut ctx = cpui::Context::new(theme(false));
        let mut target = cpui::Offscreen::new(390., 844., 1.).unwrap();
        for (flat, expected) in [(false, 0xf7f8fa), (true, 0xffffff)] {
            app.style.flat_navigation = flat;
            ctx.frame(&mut target, &mut app);
            ctx.frame(&mut target, &mut app);
            let pixels = &target.snapshot().pixels;
            for x in [0, 389] {
                assert_eq!(pixels[804 * 390 + x] & 0xffffff, expected);
            }
            assert_eq!(pixels[804 * 390 + 24] & 0xffffff, 0xffffff);
        }
    }
    fn reader_fixture() -> Reader {
        let metadata = serde_json::json!({"title":"海上日记"});
        let book = serde_json::json!({"id":uuid::Uuid::nil(),"format":"txt","metadata":metadata});
        let item = Item::parse(Kind::Book, &book).unwrap();
        let chapters = ["第一章 海风", "第二章 远岸", "第三章 灯塔"]
            .into_iter()
            .enumerate()
            .map(|(i, name)| Chapter {
                title: name.into(),
                section: Section::Text(i as u64),
            })
            .collect();
        let mut r = Reader::new(item, chapters);
        r.loaded(Page::Text("清晨五点，码头上的灯还没有熄灭。卖鱼的人把最后一只空箱子搬上岸，转身朝我们挥了挥手。\n".repeat(40)),0,1);
        r
    }
    #[test]
    fn reader_first_open_and_missing_comic_chapter_fall_back_to_start() {
        let mut reader = reader_fixture();
        let prefs = reading::ReaderPrefs::default();
        assert!(matches!(
            reader.start_task(&prefs),
            Some(Task::Read(_, Section::Text(0), 1, 0, 3, false))
        ));
        reader.chapters[0].section = Section::Pages(uuid::Uuid::nil(), 5);
        reader.item.resume = Some((Some(uuid::Uuid::from_u128(42)), 7));
        assert!(matches!(
            reader.start_task(&prefs),
            Some(Task::Read(_, Section::Pages(_, 5), 1, 0, 3, false))
        ));
        reader.item.resume = Some((Some(uuid::Uuid::nil()), 7));
        assert!(matches!(
            reader.start_task(&prefs),
            Some(Task::Read(_, Section::Pages(_, 5), 5, 0, 3, false))
        ));
    }
    #[test]
    fn reader_overlays_preserve_text_and_pending_chapter_locations() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = Library::new(dir.path().to_owned());
        app.started = true;
        app.loaded_kind = Some(Kind::Book);
        let (_requests, _responses) = controlled_worker(&mut app);
        let mut ctx = cpui::Context::new(theme(false));
        let mut r = reader_fixture();
        r.item.resume = Some((None, 1));
        r.item.scroll = 0.62;
        assert!(matches!(
            r.start_task(&app.prefs),
            Some(Task::Read(_, Section::Text(1), 1, 1, 3, false))
        ));
        app.reader = Some(r);
        let mut target = cpui::Offscreen::new(390., 844., 1.).unwrap();
        for _ in 0..4 {
            ctx.frame(&mut target, &mut app);
        }
        let body="清晨五点，码头上的灯还没有熄灭。卖鱼的人把最后一只空箱子搬上岸，转身朝我们挥了挥手。\n".repeat(40);
        app.reader.as_mut().unwrap().loaded(Page::Text(body), 1, 1);
        for _ in 0..5 {
            ctx.frame(&mut target, &mut app);
        }
        assert!((app.reader.as_ref().unwrap().item.scroll - 0.62).abs() < 0.002);
        let before = target.snapshot().pixels.clone();
        tap(&mut ctx, &mut target, &mut app, 198., 412.);
        let menu = &target.snapshot().pixels;
        assert_ne!(before[..390 * 70], menu[..390 * 70]);
        // The last ten pixels contain CPUI's fading scroll thumb.
        for y in 260..560 {
            let range = y * 390..y * 390 + 380;
            assert!(
                before[range.clone()] == menu[range],
                "text moved on row {y}"
            );
        }
        tap(&mut ctx, &mut target, &mut app, 198., 412.);
        assert!((app.reader.as_ref().unwrap().item.scroll - 0.62).abs() < 0.002);
        let mut wide = cpui::Offscreen::new(1024., 768., 1.).unwrap();
        for _ in 0..5 {
            ctx.frame(&mut wide, &mut app);
        }
        assert!((app.reader.as_ref().unwrap().item.scroll - 0.62).abs() < 0.002);
    }
    #[test]
    fn render_responsive_reader() {
        for (w, h) in [
            (320, 440),
            (360, 800),
            (390, 844),
            (430, 932),
            (719, 800),
            (720, 1024),
            (768, 1024),
            (1024, 768),
            (1200, 800),
            (1280, 720),
            (1440, 900),
            (1920, 1080),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let mut app = Library::new(dir.path().to_owned());
            app.started = true;
            app.loaded_kind = Some(Kind::Book);
            let (_requests, _responses) = controlled_worker(&mut app);
            app.reader = Some(reader_fixture());
            app.reduce_motion = true;
            let mut ctx = cpui::Context::new(theme(false));
            if w == 360 {
                ctx.set_system_text_scale(1.35);
            }
            let mut target = cpui::Offscreen::new(w as f32, h as f32, 1.).unwrap();
            for _ in 0..3 {
                ctx.frame(&mut target, &mut app);
            }
            for stage in ["body", "tools", "toc"] {
                if stage == "tools" {
                    tap(
                        &mut ctx,
                        &mut target,
                        &mut app,
                        w as f32 * 0.5,
                        h as f32 * 0.5,
                    );
                }
                if stage == "toc" {
                    tap(
                        &mut ctx,
                        &mut target,
                        &mut app,
                        w as f32 * 0.5,
                        h as f32 - if w >= 720 { 68. } else { 57. },
                    );
                }
                let shot = target.snapshot();
                assert_eq!(shot.pixels.len(), w * h);
                if let Some(out) = std::env::var_os("XMEDIA_PREVIEWS") {
                    let mut bytes = format!("P6\n{w} {h}\n255\n").into_bytes();
                    for p in &shot.pixels {
                        bytes.extend_from_slice(&p.to_be_bytes()[1..]);
                    }
                    std::fs::write(
                        PathBuf::from(out).join(format!("reader-{w}-{stage}.ppm")),
                        bytes,
                    )
                    .unwrap();
                }
            }
        }
    }
    #[test]
    fn render_responsive_library() {
        for (w, h) in [
            (320, 440),
            (360, 800),
            (390, 844),
            (430, 932),
            (719, 800),
            (720, 1024),
            (768, 1024),
            (1024, 768),
            (1200, 800),
            (1280, 720),
            (1440, 900),
            (1920, 1080),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let mut app = Library::new(dir.path().to_owned());
            app.started = true;
            app.loaded_kind = Some(Kind::Book);
            for (i, (kind, title, detail)) in [
                (Kind::Book, "海上日记", "林屿"),
                (Kind::Book, "声音的形状", "陈禾"),
                (Kind::Book, "漫游列车", "白林"),
                (Kind::Book, "小满", "季风"),
                (Kind::Book, "城市的另一面 · 2026 秋季特刊（增订版）", "许舟"),
                (Kind::Book, "云端邮局", "叶原"),
                (Kind::Book, "山野四季", "南风"),
                (Kind::Book, "夜色信笺", "陆星"),
                (Kind::Book, "树与星图", "沈南"),
                (Kind::Book, "夏日来信", "沈南"),
                (Kind::Book, "初雪之前", "顾云"),
                (Kind::Book, "雾里青山", "宋予"),
                (Kind::Music, "海上日记", "林屿"),
                (Kind::Comic, "海上日记", "6 话"),
                (Kind::Video, "海上日记", "2025"),
            ]
            .into_iter()
            .enumerate()
            {
                app.items.push(Item {
                    kind,
                    id: uuid::Uuid::from_u128(i as u128),
                    title: title.into(),
                    detail: detail.into(),
                    format: String::new(),
                    created: String::new(),
                    favorite: i == 4 || kind != Kind::Book,
                    resume: match i {
                        0 => Some((None, 6)),
                        13 => Some((Some(uuid::Uuid::from_u128(1)), 12)),
                        _ => None,
                    },
                    fraction: match i {
                        0 => Some(0.42),
                        13 => Some(0.68),
                        _ => None,
                    },
                    online: false,
                    tracking: None,
                    offline: None,
                    scroll: 0.,
                    position: 0,
                    history: String::new(),
                    last_active: None,
                    group: String::new(),
                    cover: None,
                });
            }
            let mut context = cpui::Context::new(theme(false));
            let mut target = cpui::Offscreen::new(w as f32, h as f32, 1.).unwrap();
            context.frame(&mut target, &mut app);
            let shot = target.snapshot();
            assert_eq!(shot.pixels.len(), w * h);
            assert!(
                shot.pixels.iter().any(|p| p & 0xffffff == 0xdde7ff),
                "selected destination missing at {w}"
            );
            if let Some(out) = std::env::var_os("XMEDIA_PREVIEWS") {
                let mut bytes = format!("P6\n{w} {h}\n255\n").into_bytes();
                for p in &shot.pixels {
                    bytes.extend_from_slice(&p.to_be_bytes()[1..]);
                }
                std::fs::write(PathBuf::from(out).join(format!("xmedia-{w}.ppm")), bytes).unwrap();
            }
            assert_eq!(app.kind(), Kind::Book);
            assert_eq!(app.visible_items().len(), 12);
            app.items[0].record_use();
            app.items[13].record_use();
            app.sort = 2;
            assert_eq!(app.visible_items().len(), 1);
            assert_eq!(app.visible_items()[0].kind, Kind::Book);
            app.sort = 0;
            app.query = "海上日记".into();
            assert_eq!(app.visible_items().len(), 1);
            app.go(Tab::Favorites);
            assert_eq!(app.visible_items().len(), 1);
            app.go(Tab::Library);
            if w == 390 {
                let (requests, responses) = controlled_worker(&mut app);
                let mut tap = |app: &mut Library, x, y| tap(&mut context, &mut target, app, x, y);
                tap(&mut app, 40., 800.);
                assert_eq!(app.tab, Tab::Home);
                tap(&mut app, 340., 800.);
                assert_eq!(app.tab, Tab::Settings);
                tap(&mut app, 116., 800.);
                assert_eq!(app.tab, Tab::Library);
                tap(&mut app, 309., 30.);
                assert!(app.searching);
                tap(&mut app, 36., 30.);
                assert!(!app.searching);
                tap(&mut app, 50., 30.);
                assert!(app.menu_open);
                tap(&mut app, 72., 129.);
                assert_eq!(app.pending, Some(Destination::Tab(Tab::Library)));
                assert_eq!(app.kind(), Kind::Book);
                assert_eq!(app.visible_items().len(), 12);
                assert!(matches!(
                    requests.try_recv(),
                    Ok((Command::Run(Kind::Comic, Task::Refresh), _))
                ));
                responses
                    .send(Ok(Update::Catalog {
                        kind: Kind::Comic,
                        source: app.source.clone(),
                        items: vec![app.items[13].clone()],
                        errors: vec![],
                    }))
                    .unwrap();
                context.frame(&mut target, &mut app);
                assert_eq!(app.kind(), Kind::Comic);
                assert_eq!(app.visible_items().len(), 1);
                assert_eq!(style::Style::load(dir.path()).last_kind, Some(Kind::Comic));
                continue;
            }
            if !matches!(w, 320 | 720 | 1200) {
                continue;
            }
            for kind in KINDS {
                app.remember_kind(kind);
                for tab in [Tab::Library, Tab::Favorites] {
                    app.go(tab);
                    assert!(app.visible_items().iter().all(|i| i.kind == kind));
                    context.frame(&mut target, &mut app);
                }
            }
            assert_eq!(style::Style::load(dir.path()).last_kind, Some(Kind::Video));
            for tab in [Tab::Settings, Tab::Import] {
                app.go(tab);
                context.frame(&mut target, &mut app);
            }
        }
    }
}
