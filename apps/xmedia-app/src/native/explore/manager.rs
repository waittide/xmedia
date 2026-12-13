//! The installed list is domain-specific. Store addresses belong to the account.
use super::*;
use crate::native::{connections::encode, style};
use xmedia_core::domain::preferences::DEFAULT_PLUGIN_REPO_URL;

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash)]
enum Tab {
    #[default]
    Plugins,
    Stores,
}
#[derive(Default, Clone, Copy, PartialEq, Eq, Hash)]
enum Page {
    #[default]
    Index,
    Import,
    Order,
    Plugin,
    Account,
    Store,
    Address,
}
#[derive(Default)]
pub(super) struct Manager {
    pub(super) account: auth::Account,
    pub(super) saving: Option<uuid::Uuid>,
    account_parent: Page,
    direct: bool,
    order: order::Order,
    pub(super) enter: Option<String>,
    tab: Tab,
    page: Page,
    repos: Option<Vec<String>>,

    selected: String,
    address: String,
    editing: Option<usize>,
    installed_query: String,
    market_query: String,
    expanded: Option<usize>,
    content: String,
    group: String,
    confirm: bool,
    enabled_only: bool,
    updates_only: bool,
}
impl Explore {
    pub(in crate::native) fn management_key(&self) -> impl std::hash::Hash + use<> {
        (self.manage, self.manager.tab, self.manager.page)
    }
    pub(in crate::native) fn management_title(&self) -> &'static str {
        match self.manager.page {
            Page::Order => "插件排序",
            Page::Index => "在线源管理",
            Page::Import => "导入插件",
            Page::Plugin => "插件详情",
            Page::Account if self.manager.account.login_available() => "登录与设置",
            Page::Account => "插件设置",
            Page::Store => "插件商店",
            Page::Address if self.manager.editing.is_some() => "编辑商店",
            Page::Address => "添加商店",
        }
    }
    pub(in crate::native) fn management_back(&mut self) -> bool {
        if self.manager.page == Page::Index {
            return false;
        }
        self.manager.page = if self.manager.page == Page::Account {
            self.manager.account = Default::default();
            self.manager.direct = false;
            self.manager.account_parent
        } else {
            Page::Index
        };
        self.manager.saving = None;
        self.manager.confirm = false;
        true
    }
}
fn address_list(repos: &[String], index: Option<usize>, input: &str) -> Result<Vec<String>> {
    let input = input.trim();
    ensure!(
        input.starts_with("http://") || input.starts_with("https://"),
        "请输入完整的 HTTP 或 HTTPS 地址"
    );
    let url = url::Url::parse(input).context("请输入完整的商店索引地址")?;
    ensure!(
        matches!(url.scheme(), "https" | "http")
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
            && input.chars().count() <= 512,
        "请输入有效的 HTTP 或 HTTPS 地址"
    );
    ensure!(
        !repos
            .iter()
            .enumerate()
            .any(|(i, r)| Some(i) != index && url::Url::parse(r).ok().as_ref() == Some(&url)),
        "已添加此商店"
    );
    let mut next = repos.to_vec();
    if let Some(i) = index {
        *next.get_mut(i).context("商店已移除")? = input.into();
    } else {
        ensure!(next.len() < 32, "最多可添加 32 个商店");
        next.push(input.into());
    }
    Ok(next)
}
fn matches_source(source: &Value, row: &Value) -> bool {
    let id = str_at(source, "plugin_id");
    (!id.is_empty() && id.eq_ignore_ascii_case(str_at(row, "id")))
        || (source["id"].is_string() && source["id"] == row["installed_source_id"])
        || (source["name"].is_string()
            && source["name"] == row["name"]
            && row["base_url"].is_string()
            && str_at(source, "source_url")
                .trim_end_matches('/')
                .eq_ignore_ascii_case(str_at(row, "base_url").trim_end_matches('/')))
}
fn install(k: Kind, row: &Value) -> Action {
    let item = json!({
        "domain":k.as_str(),
        "download_url":row["download_url"],
        "expected_sha256":row["sha256"],
    });
    Action::Plugin(
        Method::POST,
        "/plugins/repos/install".into(),
        json!({"items":[item]}),
    )
}
fn store_name(address: &str) -> String {
    if address == DEFAULT_PLUGIN_REPO_URL {
        return "XMedia 插件商店".into();
    }
    url::Url::parse(address)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| "自定义商店".into())
}
fn subtitle(row: &Value) -> String {
    let group = str_at(row, "group_name");
    let version = str_at(row, "version");
    let site = url::Url::parse(str_at(row, "source_url"))
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_default();
    [
        if group.is_empty() {
            site.as_str()
        } else {
            group
        },
        str_at(row, "group"),
        version,
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" · ")
}
fn matches(row: &Value, q: &str) -> bool {
    q.is_empty()
        || [
            "name",
            "group_name",
            "group",
            "source_url",
            "plugin_id",
            "description",
        ]
        .into_iter()
        .any(|key| str_at(row, key).to_lowercase().contains(q))
}
fn icon(ui: &mut Ui<'_>, name: &str, symbol: Icon) -> bool {
    ui.button(name)
        .icon(symbol)
        .icon_only()
        .ghost()
        .large()
        .aria_label(name)
        .tooltip(name)
        .clicked()
}
fn entry(ui: &mut Ui<'_>, symbol: Icon, name: &str, info: &str) -> bool {
    let t = ui.theme();
    let height = (t.font_size * 3.0 + 16.).max(64.);
    let (button, hit) = ui
        .row()
        .w_fill()
        .min_h(height)
        .items_center()
        .gap(12)
        .children_with_response(|ui| {
            ui.icon(symbol).size(21).text_color(t.accent);
            ui.column().w_fill().gap(4).children(|ui| {
                ui.text(name).font_medium().w_fill().truncate();
                if !info.is_empty() {
                    ui.text(info).muted().text_size(13).w_fill().truncate();
                }
            });
            style::button_target(ui, name, height)
        });
    button.clicked() || hit.clicked()
}
fn empty(ui: &mut Ui<'_>, icon: Icon, label: &str, action: &str) -> bool {
    let tint = ui.theme().muted_foreground;
    let space = (ui.window_size().1 * 0.14).clamp(16., 104.);
    ui.column()
        .w_fill()
        .items_center()
        .gap(12)
        .pt(space)
        .children(|ui| {
            ui.icon(icon).size(34).text_color(tint);
            ui.text(label).muted();
            !action.is_empty() && ui.button(action).primary().clicked()
        })
}
fn filter(ui: &mut Ui<'_>, query: &mut String, placeholder: &str, only: &mut bool, label: &str) {
    ui.row().w_fill().items_center().gap(8).children(|ui| {
        ui.text_input(query)
            .aria_label(placeholder)
            .placeholder(placeholder)
            .icon(Icon::Search)
            .w_fill();
        if ui
            .button(label)
            .icon(if *only { Icon::Check } else { Icon::Filter })
            .ghost()
            .clicked()
        {
            *only = !*only;
        }
    });
}
impl Manager {
    pub(super) fn submit(
        &mut self,
        ui: &Ui<'_>,
        market: &mut market::Market,
        worker: &Worker,
        k: Kind,
        action: Action,
    ) {
        if let Action::Plugin(_, ref path, ref body) = action
            && path == "/plugins/repos/install"
        {
            market.install(ui, worker, k, body.clone());
            return;
        }
        let id = market.change(ui, worker, k, action);
        if self.page != Page::Index && id.is_some() {
            self.saving = id;
        }
    }
    pub(super) fn account_from_discover(&self) -> bool {
        self.page == Page::Account && self.direct
    }
    pub(super) fn open_account(
        &mut self,
        row: &Value,
        ui: &Ui<'_>,
        worker: &Worker,
        k: Kind,
        direct: bool,
    ) {
        self.direct = direct;
        self.selected = str_at(row, "id").into();
        self.account_parent = if direct { Page::Index } else { self.page };
        self.page = Page::Account;
        self.account.open(row, ui, worker, k);
    }
    fn plugin(&mut self, row: &Value) {
        self.selected = str_at(row, "id").into();
        self.group = str_at(row, "group_name").into();
        self.page = Page::Plugin;
        self.confirm = false;
    }
    fn switch(&mut self, tab: Tab) {
        self.tab = tab;
        self.confirm = false;
        self.page = Page::Index;
    }
    pub(super) fn set_stores(&mut self, repos: Vec<String>) {
        self.repos = Some(repos);
        self.page = Page::Index;
        self.address.clear();
        self.confirm = false;
    }
    fn open_store(&mut self, address: String) {
        self.market_query.clear();
        self.updates_only = false;
        self.expanded = None;
        self.selected = address;
        self.page = Page::Store;
    }
    pub(super) fn changed(&mut self) {
        if self.page == Page::Import {
            self.content.clear();
            self.installed_query.clear();
            self.enabled_only = false;
        }
        if matches!(self.page, Page::Plugin | Page::Import) {
            self.page = Page::Index;
        }
        self.confirm = false;
    }
    fn edit(&mut self, index: Option<usize>) {
        self.page = Page::Address;
        self.editing = index;
        self.confirm = false;
        self.address = index
            .and_then(|i| self.repos.as_ref()?.get(i))
            .cloned()
            .unwrap_or_default();
    }
    pub(super) fn show(
        &mut self,
        ui: &mut Ui<'_>,
        k: Kind,
        sources: &Value,
        market: &mut market::Market,
        worker: &crate::native::Worker,
    ) -> Option<Action> {
        if self.repos != market.stores {
            self.repos.clone_from(&market.stores);
        }
        let installed = sources.as_array().map(Vec::as_slice).unwrap_or_default();
        let domain = crate::native::ui::domain(k).0;
        let mut action = None;
        let mut refresh_catalog = false;
        if self.saving.is_some() {
            ui.spinner();
        }
        match self.page {
            Page::Index => {
                let mut tab = self.tab;
                ui.segmented(&mut tab)
                    .w_fill()
                    .large()
                    .aria_label("在线源分类")
                    .children(|g| {
                        g.item(Tab::Plugins, "插件");
                        g.item(Tab::Stores, "商店");
                    });
                if self.tab != tab {
                    self.switch(tab);
                    if tab == Tab::Stores && self.repos.is_none() {
                        market.load_stores(ui, worker);
                    }
                }
                match self.tab {
                    Tab::Plugins => {
                        let enabled = installed.iter().filter(|s| s["enabled"] == true).count();
                        ui.row().w_fill().items_center().children(|ui| {
                            let compact = ui.window_size().0 < 380. || ui.theme().text_scale > 1.15;
                            let count = if compact {
                                format!("{domain} {enabled}/{}", installed.len())
                            } else {
                                format!("{domain} · 已启用 {enabled} / {}", installed.len())
                            };
                            ui.text(count).text_size(14).muted().w_fill().truncate();
                            if installed.len() > 1
                                && ui
                                    .button("排序")
                                    .icon(Icon::Sort)
                                    .ghost()
                                    .disabled(market.changing(k, "order"))
                                    .clicked()
                            {
                                self.order.begin(installed);
                                self.page = Page::Order;
                                ui.clear_focus();
                            }
                            if ui.button("导入").icon(Icon::Plus).ghost().clicked() {
                                self.page = Page::Import;
                            }
                        });
                        if installed.is_empty() {
                            if empty(ui, Icon::Package, "尚未安装插件", "浏览商店") {
                                self.switch(Tab::Stores);
                                if self.repos.is_none() {
                                    market.load_stores(ui, worker);
                                }
                            }
                        } else {
                            filter(
                                ui,
                                &mut self.installed_query,
                                "搜索插件或分组",
                                &mut self.enabled_only,
                                "已启用",
                            );
                            let query = self.installed_query.trim().to_lowercase();
                            let enabled_only = self.enabled_only;
                            let mut found = false;
                            ui.column().w_fill().gap(style::ROW_GAP).children(|ui| {
                                for source in installed.iter().filter(|s| {
                                    (!enabled_only || s["enabled"] == true) && matches(s, &query)
                                }) {
                                    found = true;
                                    let id = str_at(source, "id");
                                    let name = title(source);
                                    ui.key(id, |ui| {
                                        ui.row()
                                            .w_fill()
                                            .rounded(6)
                                            .bg_surface()
                                            .px(12)
                                            .gap(8)
                                            .items_center()
                                            .children(|ui| {
                                                if entry(ui, Icon::Package, name, &subtitle(source))
                                                {
                                                    if source["enabled"] == true {
                                                        self.enter = Some(id.into());
                                                    } else {
                                                        self.plugin(source);
                                                    }
                                                }
                                                if auth::supports(source)
                                                    && ui
                                                        .button(if market.signed_in.contains(id) {
                                                            "账号"
                                                        } else {
                                                            auth::button(source)
                                                        })
                                                        .ghost()
                                                        .aria_label(format!(
                                                            "{}{}",
                                                            name,
                                                            if market.signed_in.contains(id) {
                                                                "账号"
                                                            } else {
                                                                auth::button(source)
                                                            }
                                                        ))
                                                        .clicked()
                                                {
                                                    self.open_account(source, ui, worker, k, false);
                                                }
                                                if icon(ui, "插件详情与分组", Icon::More) {
                                                    self.plugin(source);
                                                }
                                                let mut enabled = source["enabled"] == true;
                                                if ui
                                                    .switch(&mut enabled, "")
                                                    .aria_label(format!("启用{name}"))
                                                    .disabled(market.changing(
                                                        k,
                                                        &format!("/plugins/{}", encode(id)),
                                                    ))
                                                    .changed()
                                                {
                                                    action = Some(Action::Plugin(
                                                        Method::PATCH,
                                                        format!("/plugins/{}", encode(id)),
                                                        json!({"enabled":enabled}),
                                                    ));
                                                }
                                            })
                                    });
                                }
                            });
                            if !found && empty(ui, Icon::Search, "没有符合条件的插件", "清除筛选")
                            {
                                self.installed_query.clear();
                                self.enabled_only = false;
                            }
                        }
                    }
                    Tab::Stores => {
                        ui.row().w_fill().items_center().children(|ui| {
                            ui.text("商店地址").muted().text_size(14).w_fill();
                            if icon(ui, "重新加载商店", Icon::Refresh) {
                                market.load_stores(ui, worker);
                            }
                            if ui
                                .button("添加")
                                .ghost()
                                .icon(Icon::Plus)
                                .disabled(self.repos.is_none() || market.changing(k, "stores"))
                                .clicked()
                            {
                                self.edit(None);
                            }
                        });
                        if market.loading_stores() {
                            ui.spinner();
                        }
                        if let Some(repos) = &self.repos {
                            let mut open = None;
                            let mut edit = None;
                            ui.column().w_fill().gap(style::ROW_GAP).children(|ui| {
                                for (i, address) in repos.iter().enumerate() {
                                    let label = store_name(address);
                                    ui.row()
                                        .w_fill()
                                        .items_center()
                                        .gap(6)
                                        .px(12)
                                        .bg_surface()
                                        .rounded(6)
                                        .children(|ui| {
                                            let info = if address == DEFAULT_PLUGIN_REPO_URL {
                                                "waittide / xmedia-source"
                                            } else {
                                                address.split(['?', '#']).next().unwrap_or_default()
                                            };
                                            if entry(ui, Icon::Globe, &label, info) {
                                                open = Some(address.clone());
                                            }
                                            if icon(ui, "编辑商店", Icon::Edit) {
                                                edit = Some(i);
                                            }
                                        });
                                }
                            });
                            if repos.is_empty()
                                && empty(ui, Icon::Globe, "还没有商店", "恢复默认商店")
                            {
                                action = Some(Action::Stores(Some(vec![
                                    DEFAULT_PLUGIN_REPO_URL.into(),
                                ])));
                            }
                            if repos.len() > 1 && ui.button("浏览全部商店").w_fill().clicked()
                            {
                                open = Some(String::new());
                            }
                            if let Some(address) = open {
                                market.load(ui, worker, k, address.clone(), false);
                                self.open_store(address);
                            }
                            if let Some(i) = edit {
                                self.edit(Some(i));
                            }
                        }
                    }
                }
            }
            Page::Order => return self.order.show(ui, installed, self.saving.is_some()),
            Page::Import => {
                ui.text(format!("{domain}插件源码")).font_medium();
                ui.textarea(&mut self.content)
                    .aria_label("插件源码")
                    .multiline(8)
                    .placeholder("在此粘贴插件脚本")
                    .w_fill();
                ui.text("仅导入你信任的插件。").muted().text_size(13);
                if ui
                    .button("导入")
                    .primary()
                    .w_fill()
                    .disabled(self.content.trim().is_empty() || self.saving.is_some())
                    .clicked()
                {
                    ui.clear_focus();
                    action = Some(Action::Plugin(
                        Method::POST,
                        format!("/plugins/import?domain={}", k.as_str()),
                        json!({"domain":k.as_str(),"content":self.content.trim()}),
                    ));
                }
            }
            Page::Account => {
                let row = installed.iter().find(|s| s["id"] == self.selected)?;
                let mut open = None;
                self.account.show(ui, row, k, worker, &mut open);
                if let Some(url) = open
                    && webbrowser::open(&url).is_err()
                {
                    ui.toast("未能打开浏览器，请复制链接").danger();
                }
            }
            Page::Plugin => {
                let row = installed.iter().find(|s| s["id"] == self.selected)?;
                ui.row().w_fill().items_center().gap(8).children(|ui| {
                    ui.text(title(row))
                        .font_medium()
                        .text_size(18)
                        .w_fill()
                        .line_clamp(2);
                    ui.text(str_at(row, "version")).text_size(13).muted();
                });
                for key in ["source_url", "comment"] {
                    let value = str_at(row, key);
                    if !value.is_empty() {
                        ui.text(value).muted().selectable().w_fill();
                    }
                }
                if auth::supports(row) {
                    if ui
                        .button(if row["auth"].is_object() {
                            "登录与设置"
                        } else {
                            "插件设置"
                        })
                        .icon(if row["auth"].is_object() {
                            Icon::Key
                        } else {
                            Icon::Settings
                        })
                        .w_fill()
                        .clicked()
                    {
                        self.open_account(row, ui, worker, k, false);
                    }
                } else {
                    ui.text("此插件未提供登录或设置项")
                        .muted()
                        .text_size(13)
                        .w_fill();
                }
                ui.text("分组").font_medium();
                ui.text_input(&mut self.group)
                    .w_fill()
                    .placeholder("分组（可选）")
                    .aria_label("插件分组");
                let path = format!("/plugins/{}", encode(&self.selected));
                if ui
                    .button("保存分组")
                    .w_fill()
                    .primary()
                    .disabled(
                        self.group.trim() == str_at(row, "group_name") || market.changing(k, &path),
                    )
                    .clicked()
                {
                    action = Some(Action::Plugin(
                        Method::PATCH,
                        path.clone(),
                        json!({"group_name":self.group.trim()}),
                    ));
                }
                if self.remove(ui, "卸载插件") {
                    action = Some(Action::Plugin(Method::DELETE, path, Value::Null));
                }
            }
            Page::Address => {
                let repos = self.repos.as_ref()?;
                ui.text("索引地址").font_medium();
                ui.text_input(&mut self.address)
                    .aria_label("商店索引地址")
                    .placeholder("https://…/index.min.json")
                    .w_fill();
                ui.text("各媒体类型共用商店地址。")
                    .muted()
                    .text_size(13)
                    .w_fill();
                if ui
                    .button("保存")
                    .w_fill()
                    .primary()
                    .disabled(self.address.trim().is_empty() || market.changing(k, "stores"))
                    .clicked()
                {
                    match address_list(repos, self.editing, &self.address) {
                        Ok(next) => {
                            ui.clear_focus();
                            action = Some(Action::Stores(Some(next)));
                        }
                        Err(e) => {
                            ui.toast(e.to_string()).danger();
                        }
                    }
                }
                if let Some(i) = self.editing
                    && self.remove(ui, "移除商店")
                {
                    let mut next = self.repos.clone()?;
                    next.remove(i);
                    action = Some(Action::Stores(Some(next)));
                }
            }
            Page::Store => {
                let loading = market.loading(k, &self.selected);
                let catalog = market.show(ui, k, &self.selected);
                let repos = catalog.map(|v| list(v, "repos")).unwrap_or_default();
                let label = if self.selected.is_empty() {
                    "全部商店".into()
                } else {
                    repos
                        .first()
                        .and_then(|r| r["name"].as_str())
                        .map(str::to_owned)
                        .unwrap_or_else(|| store_name(&self.selected))
                };
                let refresh = ui.row().w_fill().items_center().children(|ui| {
                    ui.column().w_fill().gap(3).children(|ui| {
                        ui.text(format!("{domain} · {label}"))
                            .font_medium()
                            .w_fill()
                            .truncate();
                        if let Some(date) = market.timestamp(k, &self.selected) {
                            ui.text(if loading {
                                "正在刷新…".into()
                            } else {
                                format!("缓存于 {date}")
                            })
                            .text_size(12)
                            .muted()
                            .w_fill()
                            .truncate();
                        }
                    });
                    ui.button("刷新商店")
                        .icon(Icon::Refresh)
                        .tooltip("刷新商店")
                        .ghost()
                        .large()
                        .icon_only()
                        .disabled(loading)
                        .clicked()
                });
                refresh_catalog = refresh;
                let Some(catalog) = catalog else {
                    if refresh {
                        market.load(ui, worker, k, self.selected.clone(), true);
                    }
                    return None;
                };
                let danger = ui.theme().danger;
                for err in list(catalog, "errors") {
                    ui.text(format!(
                        "{} · {}",
                        store_name(str_at(err, "repo_url")),
                        if str_at(err, "error").contains("failed to lookup") {
                            "无法连接，请检查网络后刷新"
                        } else {
                            str_at(err, "error")
                        }
                    ))
                    .text_color(danger)
                    .w_fill()
                    .line_clamp(3);
                }
                let entries = list(catalog, "plugins");
                if !entries.is_empty() {
                    filter(
                        ui,
                        &mut self.market_query,
                        "搜索商店插件",
                        &mut self.updates_only,
                        "可更新",
                    );
                }
                let query = self.market_query.trim().to_lowercase();
                let mut found = false;
                ui.column().w_fill().gap(style::ROW_GAP).children(|ui| {
                    for (index, row) in entries.iter().enumerate() {
                        let source = installed.iter().find(|s| matches_source(s, row));
                        let update = source.is_some_and(|s| {
                            xmedia_source::crud::is_newer_version(
                                str_at(row, "version"),
                                str_at(s, "version"),
                            )
                        });
                        if (self.updates_only && !update) || !matches(row, &query) {
                            continue;
                        }
                        found = true;
                        let installed = source.is_some() && !update;
                        let open = self.expanded == Some(index);
                        ui.key(index, |ui| {
                            ui.column()
                                .w_fill()
                                .bg_surface()
                                .rounded(6)
                                .px(12)
                                .children(|ui| {
                                    ui.row().w_fill().items_center().gap(10).children(|ui| {
                                        let symbol = if open {
                                            Icon::ChevronDown
                                        } else {
                                            Icon::ChevronRight
                                        };
                                        if entry(ui, symbol, title(row), &subtitle(row)) {
                                            self.expanded = (!open).then_some(index);
                                        }
                                        if market.installing(k, str_at(row, "download_url")) {
                                            ui.spinner();
                                        } else if installed {
                                            ui.text("已安装").muted().text_size(13);
                                        } else if ui
                                            .button(if update { "更新" } else { "安装" })
                                            .aria_label(format!(
                                                "{}{}",
                                                if update { "更新" } else { "安装" },
                                                title(row)
                                            ))
                                            .clicked()
                                        {
                                            action = Some(install(k, row));
                                        }
                                    });
                                    if open {
                                        ui.column().w_fill().pb(12).gap(6).children(|ui| {
                                            for key in ["description", "base_url", "repo_name"] {
                                                let value = str_at(row, key);
                                                if !value.is_empty() {
                                                    ui.text(value)
                                                        .text_size(14)
                                                        .w_fill()
                                                        .muted()
                                                        .selectable();
                                                }
                                            }
                                        });
                                    }
                                })
                        });
                    }
                });
                if !found
                    && list(catalog, "errors").is_empty()
                    && empty(
                        ui,
                        Icon::Package,
                        if entries.is_empty() {
                            "当前类型暂无插件"
                        } else {
                            "没有匹配的插件"
                        },
                        if entries.is_empty() {
                            ""
                        } else {
                            "清除筛选"
                        },
                    )
                {
                    self.market_query.clear();
                    self.updates_only = false;
                }
            }
        }
        if refresh_catalog {
            market.load(ui, worker, k, self.selected.clone(), true);
        }
        action
    }
    fn remove(&mut self, ui: &mut Ui<'_>, label: &str) -> bool {
        if self.saving.is_some() {
            return false;
        }
        if self.confirm {
            ui.text(if self.page == Page::Address {
                "移除后会保留已安装的插件。"
            } else {
                "确定卸载此插件？"
            })
            .w_fill();
            ui.row().w_fill().gap(8).children(|ui| {
                if ui.button("取消").w_fill().clicked() {
                    self.confirm = false;
                }
                ui.button("确认").w_fill().clicked()
            })
        } else {
            if ui.button(label).w_fill().ghost().clicked() {
                self.confirm = true;
            }
            false
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installation_keeps_store_state_and_hash() {
        let row = json!({"id":"demo","name":"Demo","version":"2","has_update":true,"sha256":"abc","download_url":"https://example.org/p.js"});
        let Action::Plugin(Method::POST, path, body) = install(Kind::Book, &row) else {
            panic!()
        };
        assert_eq!(path, "/plugins/repos/install");
        assert_eq!(body["items"][0]["expected_sha256"], "abc");
        assert_eq!(body["items"][0]["domain"], "book");
        let mut manager = Manager::default();
        manager.switch(Tab::Stores);
        manager.open_store("demo".into());
        manager.market_query = "demo".into();
        let source = json!({"id":"installed","plugin_id":"demo","version":"2"});
        assert!(matches_source(&source, &row));
        assert!(manager.page == Page::Store);
        assert_eq!(manager.market_query, "demo");
    }
    #[test]
    fn edit_store_validates_urls_without_losing_order() {
        let initial = vec!["https://a.test/".to_string(), "https://b.test/".to_string()];
        assert!(address_list(&initial, None, "https://a.test").is_err());
        assert!(address_list(&initial, None, "file:///tmp/index").is_err());
        assert!(address_list(&initial, Some(3), "https://c.test").is_err());
        let next = address_list(&initial, Some(0), " https://c.test/index.json ").unwrap();
        assert_eq!(next, ["https://c.test/index.json", "https://b.test/"]);
    }
}
