use super::*;
use connections::Section;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub(super) enum SettingsPage {
    #[default]
    Index,
    Server,
    Sources,
    Sync,
    Storage,
    Style,
    Manage,
    Config,
    Reader,
    Picture,
    Online,
    Marks,
    Rules(rules::Mode),
    History,
    Cache,
    Favorites,
    About,
    Exit,
}
impl SettingsPage {
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Index => "我的",
            Self::Config => "设置",
            Self::Reader => "阅读设置",
            Self::Picture => "漫画设置",
            Self::Server => "连接服务器",
            Self::Sources => "媒体源",
            Self::Sync => "数据同步",
            Self::Storage => "本机存储",
            Self::Style => "外观与字体",
            Self::Manage => "媒体库管理",
            Self::Online => "在线源管理",
            Self::Marks => "书签",
            Self::History => "使用记录",
            Self::Cache => "缓存管理",
            Self::Favorites => "我的收藏",
            Self::Rules(mode) => mode.label(),
            Self::About => "关于",
            Self::Exit => "退出",
        }
    }
    fn icon(self) -> Icon {
        match self {
            Self::Index => Icon::User,
            Self::Config => Icon::Settings,
            Self::Reader => Icon::Text,
            Self::Picture => Icon::Image,
            Self::Server => Icon::Server,
            Self::Sources => Icon::Globe,
            Self::Sync => Icon::Refresh,
            Self::Storage => Icon::Folder,
            Self::Style => Icon::Palette,
            Self::Manage => Icon::Folders,
            Self::Online => Icon::Globe,
            Self::Marks => Icon::Bookmark,
            Self::History => Icon::History,
            Self::Cache => Icon::Database,
            Self::Favorites => Icon::Heart,
            Self::Rules(rules::Mode::Replace) => Icon::Replace,
            Self::Rules(rules::Mode::Title) => Icon::ListTree,
            Self::Rules(rules::Mode::Dictionary) => Icon::FileFont,
            Self::Rules(rules::Mode::Highlight) => Icon::Tag,
            Self::About => Icon::Info,
            Self::Exit => Icon::Close,
        }
    }
}
impl Library {
    pub(super) fn settings_page(&mut self, ui: &mut Ui<'_>, width: f32) {
        if self.selection.cache_only {
            self.select_items(ui);
            return;
        }
        if self.manage.active {
            if let Some(task) = self
                .manage
                .show(ui, self.source == "本机媒体库", self.kind())
            {
                self.send(ui, task);
            }
            return;
        }
        match self.settings {
            SettingsPage::Index => self.settings_index(ui),
            SettingsPage::Online => {
                let k = self.kind();
                if let Some(task) =
                    self.explore
                        .show(ui, k, width, self.busy, &mut self.market, &self.worker)
                {
                    self.send(ui, task);
                }
            }
            SettingsPage::Config => self.config_page(ui),
            SettingsPage::Storage => self.storage_page(ui),
            SettingsPage::Reader | SettingsPage::Picture => {
                let before = self.prefs.clone();
                self.prefs
                    .options(ui, self.settings == SettingsPage::Picture);
                if self.prefs != before
                    && let Err(e) = self.prefs.save()
                {
                    self.error = e.to_string();
                }
            }
            SettingsPage::Marks => self.all_marks(ui),
            SettingsPage::History => self.records(ui),
            SettingsPage::Cache => self.cache_page(ui),
            SettingsPage::Rules(mode) => {
                let path = home::state_path(&self.data, &self.source, self.kind(), "rules");
                if let Err(e) = self.rules.show(ui, mode, &path) {
                    self.error = e.to_string();
                }
            }
            SettingsPage::About => {
                ui.image(&self.logo).size(64, 64);
                ui.heading(format!("XMedia {}", env!("CARGO_PKG_VERSION")));
                ui.text("Rust · CPUI 0.3 · MIT").muted();
                ui.text("界面与导航参考 Legado with MD3 3.26.34").w_fill();
                ui.text("https://github.com/HapeLee/legado-with-MD3")
                    .selectable()
                    .w_fill();
                if ui.button("复制版本信息").clicked() {
                    ui.copy_text(format!(
                        "XMedia {} · {}",
                        env!("CARGO_PKG_VERSION"),
                        std::env::consts::OS
                    ));
                }
            }
            SettingsPage::Exit => {
                ui.text("确定退出 XMedia？");
                if ui.button("退出").primary().clicked() {
                    ui.request_close();
                }
            }
            SettingsPage::Server => self.server_form(ui),
            SettingsPage::Manage => {
                if !self.busy && ui.button("重新加载").clicked() {
                    self.send(ui, manage::Request::load(manage::Panel::Libraries));
                }
            }
            SettingsPage::Style => self.appearance_page(ui),
            page => {
                let section = match page {
                    SettingsPage::Sync => Section::Sync,
                    _ => Section::Repositories,
                };
                if let Some(task) =
                    self.connections
                        .ui(ui, self.source == "本机媒体库", &self.items, section)
                {
                    self.send(ui, task);
                }
            }
        }
    }
    pub(super) fn open_settings(&mut self, ui: &mut Ui<'_>, page: SettingsPage) {
        self.cancel_route();
        match page {
            SettingsPage::Cache => {
                self.settings = page;
                self.open_cache(ui);
            }
            SettingsPage::Online => self.load_sources(ui, self.kind(), Destination::Settings(page)),
            SettingsPage::Marks => {
                self.marks = Default::default();
                self.send(
                    ui,
                    Task::Marks(format!("/{}/bookmarks", self.kind().as_str()), None),
                );
            }
            SettingsPage::Storage => {
                self.storage.discard();
                self.settings = page;
            }
            SettingsPage::Favorites => self.navigate(ui, Tab::Favorites),
            SettingsPage::Rules(_) => {
                self.rules.reset();
                self.settings = page;
            }
            SettingsPage::Manage => self.send(ui, manage::Request::load(manage::Panel::Libraries)),
            SettingsPage::Sync | SettingsPage::Sources => {
                self.send(ui, Task::Host(Box::new(connections::Action::Status)));
                if self.busy {
                    self.pending = Some(Destination::Settings(page));
                }
            }
            _ => self.settings = page,
        }
    }
    fn settings_rows(&mut self, ui: &mut Ui<'_>, entries: &[SettingsPage], filter: bool) {
        let t = ui.theme();
        let height = style::row_height(ui);
        let query = self.settings_query.trim().to_lowercase();
        let mut target = None;
        let mut found = false;
        ui.column().w_fill().gap(style::ROW_GAP).children(|ui| {
            for &page in entries {
                if filter && !page.title().to_lowercase().contains(&query) {
                    continue;
                }
                found = true;
                let (button, hit) = ui
                    .row()
                    .w_fill()
                    .min_h(height)
                    .items_center()
                    .gap(12)
                    .px(16)
                    .rounded(5)
                    .bg(t.surface)
                    .hover(|s| s.bg(t.muted))
                    .children_with_response(|ui| {
                        ui.icon(page.icon()).size(20).text_color(t.muted_foreground);
                        let label = if !filter && page == SettingsPage::Server {
                            self.source.as_str()
                        } else {
                            page.title()
                        };
                        ui.text(label).text_size(16).w_fill().truncate();
                        ui.icon(Icon::ChevronRight)
                            .size(16)
                            .text_color(t.muted_foreground);
                        style::button_target(ui, label, height)
                    });
                if (button.clicked() || hit.clicked()) && !self.busy {
                    target = Some(page);
                }
            }
            if !found {
                ui.text("没有匹配的设置").muted();
                if ui.button("清空搜索").ghost().clicked() {
                    self.settings_query.clear();
                }
            }
        });
        if let Some(page) = target {
            if filter {
                self.settings_parent = SettingsPage::Config;
            }
            self.open_settings(ui, page);
        }
    }
    fn config_page(&mut self, ui: &mut Ui<'_>) {
        use SettingsPage as P;
        ui.column().w_fill().pb(8).children(|ui| {
            ui.text_input(&mut self.settings_query)
                .icon(Icon::Search)
                .placeholder("搜索设置")
                .aria_label("搜索设置")
                .w_fill();
        });
        let mut entries = vec![P::Style];
        if matches!(self.kind(), Kind::Book | Kind::Comic) {
            entries.extend([P::Reader, P::Picture]);
        }
        entries.extend([P::Storage, P::Cache, P::Sync, P::Server, P::Manage]);
        self.settings_rows(ui, &entries, true);
    }
    fn settings_index(&mut self, ui: &mut Ui<'_>) {
        use SettingsPage as P;
        self.settings_rows(ui, &[P::Server, P::Config], false);
        let mut entries = vec![P::Online];
        if self.kind() == Kind::Book {
            entries.extend(
                [
                    rules::Mode::Replace,
                    rules::Mode::Title,
                    rules::Mode::Dictionary,
                    rules::Mode::Highlight,
                ]
                .map(P::Rules),
            );
        }
        let mut media = vec![P::Favorites];
        if self.kind() != Kind::Video {
            media.push(P::Marks);
        }
        media.extend([
            P::History,
            P::Manage,
            P::Sources,
            P::Sync,
            P::Storage,
            P::Cache,
        ]);
        let mut other = vec![P::About];
        if !cfg!(any(target_os = "android", target_os = "ios")) {
            other.push(P::Exit);
        }
        for (name, pages) in [("规则", entries), ("媒体与服务", media), ("应用", other)] {
            if self.tab != Tab::Settings || self.settings != P::Index {
                break;
            }
            let accent = ui.theme().accent;
            ui.column().w_fill().gap(8).children(|ui| {
                ui.row().px(12).children(|ui| {
                    ui.text(name).text_size(13).font_medium().text_color(accent);
                });
                self.settings_rows(ui, &pages, false);
            });
        }
    }
    fn server_form(&mut self, ui: &mut Ui<'_>) {
        ui.text(&self.source).muted().w_fill();
        if self.source != "本机媒体库" && ui.button("切换到本机媒体库").icon(Icon::Folder).clicked()
        {
            self.send(ui, Task::Local);
        }
        ui.column().w_fill().gap(12).children(|ui| {
            ui.text("服务器地址").font_medium();
            ui.text_input(&mut self.login.url)
                .icon(Icon::Globe)
                .placeholder("https://media.example.com")
                .w_fill();
            ui.text("账号").font_medium();
            ui.text_input(&mut self.login.user)
                .icon(Icon::User)
                .placeholder("用户名")
                .w_fill();
            let submit = ui
                .text_input(&mut self.login.password)
                .password()
                .placeholder("密码")
                .w_fill()
                .submitted();
            ui.text("登录信息仅在本次运行期间使用。远程连接推荐 HTTPS。")
                .muted()
                .text_sm()
                .w_fill();
            if (ui
                .button("连接")
                .primary()
                .large()
                .disabled(self.busy)
                .clicked()
                || submit)
                && !self.busy
            {
                let task = Task::Login(
                    self.login.url.clone(),
                    self.login.user.clone(),
                    std::mem::take(&mut self.login.password),
                );
                self.send(ui, task);
            }
        });
    }
}
