//! Content layout follows the section contract shared with the original client.
use super::*;
use crate::native::{Command, client::Cover, connections::encode, style};
use cpui::{Align, Color, Scrollbar};
use std::{collections::HashMap, sync::Arc};

fn text<'a>(v: &'a Value, keys: &[&str]) -> &'a str {
    keys.iter()
        .map(|key| str_at(v, key).trim())
        .find(|s| !s.is_empty())
        .unwrap_or("")
}
fn category(k: Kind, source: &str, id: &str) -> Action {
    let mut body = json!({"source_id":source,"page":1});
    if !id.is_empty() {
        body[if matches!(k, Kind::Book | Kind::Video) {
            "category_id"
        } else {
            "explore_url"
        }] = json!(id);
    }
    Action::Query(
        if k == Kind::Video {
            "browse"
        } else {
            "explore"
        }
        .into(),
        body,
    )
}
fn home(source: &str) -> Action {
    Action::Query("home".into(), json!({"source_id":source,"page":1}))
}
fn search(query: &str, id: &str) -> Action {
    Action::Query(
        "search".into(),
        json!({"keyword":query.trim(),"source_ids":(!id.is_empty()).then_some([id]),"page":1}),
    )
}
impl Explore {
    pub(in crate::native) fn plugin_open(&self) -> bool {
        !self.manage && !self.source.is_empty()
    }
    pub(in crate::native) fn plugin_landing(&self) -> bool {
        !self.from_manager
            && (self.stack.is_empty() || matches!(self.stack.last(), Some(View::Results(..))))
    }
    pub(in crate::native) fn direct_account(&self) -> bool {
        self.manager.account_from_discover()
    }
    pub(in crate::native) fn view_key(&self) -> (String, String, String, u64) {
        if let Some(View::Results(endpoint, body, _)) = self.stack.last() {
            (
                self.source.clone(),
                endpoint.clone(),
                text(body, &["category_id", "explore_url", "keyword"]).into(),
                body["page"].as_u64().unwrap_or(1),
            )
        } else {
            (self.source.clone(), String::new(), String::new(), 0)
        }
    }
    pub(super) fn source_row(&self) -> Option<&Value> {
        self.sources
            .as_array()?
            .iter()
            .find(|r| r["id"] == self.source)
    }
    pub(super) fn enter_plugin(&mut self, id: String, k: Kind, from_manager: bool) -> Option<Task> {
        self.cancel();
        self.source = id;
        self.filters = json!({});
        self.filters_open = false;
        self.from_manager = from_manager;
        self.manage = false;
        self.stack.clear();
        self.query.clear();
        self.header_action = None;
        let row = self.source_row()?;
        let action = if row["has_home"] == true {
            Some(home(&self.source))
        } else if row["has_explore"] == true || !list(row, "explore_categories").is_empty() {
            Some(category(k, &self.source, ""))
        } else {
            None
        };
        self.search_open = action.is_none();
        action.map(|a| Task::Online(k, Box::new(a)))
    }
    pub(in crate::native) fn plugin_header(&mut self, ui: &mut Ui<'_>, k: Kind, worker: &Worker) {
        let Some(source) = self
            .sources
            .as_array()
            .into_iter()
            .flatten()
            .find(|v| v["id"] == self.source)
        else {
            return;
        };
        let root = self.stack.is_empty() || matches!(self.stack.last(), Some(View::Results(..)));
        let name = match self.stack.last() {
            Some(View::Detail(v)) if v["item_type"] == "playlist" => "歌单",
            Some(View::Detail(_)) => "作品详情",
            Some(View::Chapter(..)) => "在线阅读",
            _ => title(source),
        };
        ui.text(name)
            .text_size(18)
            .font_medium()
            .w_fill()
            .truncate();
        if self.processing() {
            ui.row().w(24).center().children(|ui| {
                ui.spinner();
            });
        }
        if auth::supports(source) && tool(ui, "登录与设置", Icon::Settings) {
            self.pending = None;
            self.manage = true;
            self.manager.open_account(source, ui, worker, k, true);
            return;
        }
        if !root {
            if self.pending.is_some() && tool(ui, "取消加载", Icon::Close) {
                self.pending = None;
            }
            return;
        }
        if ui.window_size().0 >= 600. {
            if search_box(ui, &mut self.query, Some(258.)) {
                self.header_action = Some(search(&self.query, &self.source));
            }
        } else if tool(ui, "搜索插件内容", Icon::Search) {
            self.search_open = !self.search_open;
            ui.clear_focus();
        }
        if self.pending.is_some() {
            if tool(ui, "取消加载", Icon::Close) {
                self.pending = None;
            }
        } else if tool(ui, "刷新内容", Icon::Refresh) {
            self.header_action = Some(match self.stack.last() {
                Some(View::Results(endpoint, payload, _)) => {
                    Action::Query(endpoint.clone(), payload.clone())
                }
                _ if source["has_home"] == true => home(&self.source),
                _ => category(k, &self.source, ""),
            });
        }
    }
    pub(super) fn hub(&mut self, ui: &mut Ui<'_>, k: Kind, busy: bool) -> Option<Task> {
        let sources = self.sources.as_array()?;
        if !sources.iter().any(|s| s["enabled"] == true) {
            let top = crate::native::ui::empty_top(ui.window_size().1);
            ui.column()
                .w_fill()
                .pt(top)
                .items_center()
                .gap(8)
                .children(|ui| {
                    ui.icon(Icon::Compass).size(32);
                    ui.text("当前没有发现源").text_size(14);
                    if ui.button("管理在线源").ghost().clicked() {
                        self.manage = true;
                    }
                });
            return None;
        }
        if search_box(ui, &mut self.query, None) && !busy {
            return self.search(k, self.query.clone());
        }
        let mut enter = None;
        ui.column().w_fill().gap(style::ROW_GAP).children(|ui| {
            for source in sources.iter().filter(|s| s["enabled"] == true) {
                let name = title(source);
                let height = style::row_height(ui);
                let (button, row) = ui
                    .row()
                    .w_fill()
                    .min_h(height)
                    .bg_surface()
                    .px(12)
                    .py(6)
                    .rounded(6)
                    .gap(12)
                    .items_center()
                    .children_with_response(|ui| {
                        ui.icon(Icon::Globe).size(19);
                        ui.column().w_fill().gap(3).children(|ui| {
                            ui.text(name).font_medium().w_fill().truncate();
                            let group = str_at(source, "group_name");
                            if !group.is_empty() {
                                ui.text(group).muted().text_size(13).w_fill().truncate();
                            }
                        });
                        ui.icon(Icon::ChevronRight).size(16);
                        style::button_target(ui, name, height)
                    });
                if (button.clicked() || row.clicked()) && !busy {
                    enter = Some(str_at(source, "id").to_string());
                }
            }
        });
        self.enter_plugin(enter?, k, false)
    }
    pub(super) fn plugin_tools(&mut self, ui: &mut Ui<'_>, k: Kind) -> Option<Action> {
        if self.search_open && ui.window_size().0 < 600. && search_box(ui, &mut self.query, None) {
            return Some(search(&self.query, &self.source));
        }
        let source = self
            .sources
            .as_array()?
            .iter()
            .find(|s| s["id"] == self.source)?;
        let fields = list(source, "filters_schema");
        let (endpoint, current, returned) = match self.stack.last() {
            Some(View::Results(e, p, data)) => (
                e.as_str(),
                text(p, &["category_id", "explore_url"]),
                list(data, "categories"),
            ),
            _ => ("", "", &[][..]),
        };
        let cats = if returned.is_empty() {
            list(source, "explore_categories")
        } else {
            returned
        };
        let has_home = source["has_home"] == true;
        let show_all = cats.is_empty() && source["has_explore"] == true;
        let mut action = None;
        if !cats.is_empty() || show_all || endpoint == "search" && has_home || !fields.is_empty() {
            ui.row().w_fill().items_center().gap(4).children(|ui| {
                ui.scroll()
                    .flex_row()
                    .w_fill()
                    .gap(6)
                    .items_center()
                    .scrollbar(Scrollbar::Never)
                    .children(|ui| {
                        if has_home && tab(ui, "推荐", endpoint == "home") {
                            action = Some(home(&self.source));
                        }
                        if show_all && tab(ui, "分类", matches!(endpoint, "browse" | "explore")) {
                            action = Some(category(k, &self.source, ""));
                        }
                        for cat in cats {
                            let id = text(cat, &["id", "url"]);
                            let name = text(cat, &["title", "name"]);
                            if !id.is_empty() && !name.is_empty() && tab(ui, name, current == id) {
                                action = Some(category(k, &self.source, id));
                            }
                        }
                    });
                if !fields.is_empty() && tool(ui, "搜索筛选", Icon::Filter) {
                    self.filters_open = !self.filters_open;
                    self.search_open = true;
                }
            });
        }
        if self.filters_open
            && filter_fields(ui, fields, &mut self.filters, !self.query.trim().is_empty())
        {
            self.filters_open = false;
            action = Some(search(&self.query, &self.source));
        }
        action
    }
}
fn filter_fields(ui: &mut Ui<'_>, schema: &[Value], values: &mut Value, can_search: bool) -> bool {
    for field in schema {
        let key = str_at(field, "key");
        if key.is_empty() {
            continue;
        }
        let options = list(field, "options");
        let label = str_at(field, "label");
        let ty = str_at(field, "type");
        if ty == "check" {
            let exclude = field["can_exclude"] == true;
            if options.is_empty() {
                let mut selected = if values[key] == true {
                    1
                } else if values[key] == "exclude" {
                    2
                } else {
                    0
                };
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.text(label).w_fill();
                    let mut variants = vec![(0, "全部"), (1, "包含")];
                    if exclude {
                        variants.push((2, "排除"));
                    }
                    if ui
                        .select(&mut selected, &variants)
                        .w(106)
                        .aria_label(label)
                        .changed()
                    {
                        values[key] = match selected {
                            1 => json!(true),
                            2 => json!("exclude"),
                            _ => Value::Null,
                        };
                    }
                });
            } else {
                ui.text(label).font_medium();
                ui.scroll().flex_row().w_fill().gap(6).children(|ui| {
                    for option in options {
                        let value = &option["value"];
                        let name = str_at(option, "label");
                        let mut yes = list(&values[key], "included").to_vec();
                        let mut no = list(&values[key], "excluded").to_vec();
                        let active = yes.contains(value);
                        let excluded = no.contains(value);
                        let title = if excluded {
                            format!("排除 {name}")
                        } else {
                            name.into()
                        };
                        if tab(ui, &title, active || excluded) {
                            yes.retain(|v| v != value);
                            no.retain(|v| v != value);
                            if active && exclude {
                                no.push(value.clone());
                            } else if !active && !excluded {
                                yes.push(value.clone());
                            }
                            values[key] = json!({"included":yes,"excluded":no});
                        }
                    }
                });
            }
        } else {
            let mut choices = vec![(String::new(), "全部")];
            choices.extend(
                options
                    .iter()
                    .map(|o| (str_at(o, "value").into(), str_at(o, "label"))),
            );
            let mut selected = values[key]
                .as_str()
                .unwrap_or_else(|| str_at(&values[key], "value"))
                .to_owned();
            ui.text(label).font_medium();
            ui.row().w_fill().items_center().gap(6).children(|ui| {
                let mut changed = ui
                    .select(&mut selected, &choices)
                    .aria_label(label)
                    .w_fill()
                    .changed();
                let sort = ty == "sort" && field["can_ascend"] == true;
                let mut ascending = values[key]["ascending"] == true;
                if sort
                    && ui
                        .button(if ascending { "升序" } else { "降序" })
                        .disabled(selected.is_empty())
                        .ghost()
                        .clicked()
                {
                    ascending = !ascending;
                    changed = true;
                }
                if changed {
                    let order = if ascending { "asc" } else { "desc" };
                    values[key] = if sort && !selected.is_empty() {
                        json!({"value":selected,"ascending":ascending,"order":order})
                    } else {
                        json!(selected)
                    };
                }
            });
        }
    }
    ui.row().w_fill().gap(8).children(|ui| {
        if ui.button("重置").w_fill().clicked() {
            *values = json!({});
        }
        ui.button("应用筛选")
            .primary()
            .w_fill()
            .disabled(!can_search)
            .clicked()
    })
}
pub(super) fn chapters(
    ui: &mut Ui<'_>,
    chapters: &[Value],
    query: &mut String,
    reverse: &mut bool,
) -> Option<usize> {
    let mut selected = None;
    ui.row().w_fill().items_center().gap(6).children(|ui| {
        ui.text(format!("目录 · {}", chapters.len()))
            .text_size(16)
            .font_medium()
            .truncate()
            .w_fill();
        if ui
            .button(if *reverse { "倒序" } else { "正序" })
            .icon(Icon::Sort)
            .ghost()
            .clicked()
        {
            *reverse = !*reverse;
        }
    });
    if chapters.len() > 10 {
        ui.text_input(query)
            .icon(Icon::Search)
            .placeholder("搜索章节")
            .aria_label("搜索章节")
            .w_fill();
    }
    let needle = query.trim().to_lowercase();
    let mut found = false;
    ui.column().w_fill().gap(style::ROW_GAP).children(|ui| {
        for n in 0..chapters.len() {
            let i = if *reverse { chapters.len() - n - 1 } else { n };
            let ch = &chapters[i];
            let name = title(ch);
            if !needle.is_empty() && !name.to_lowercase().contains(&needle) {
                continue;
            }
            found = true;
            let volume = ch["is_volume"] == true;
            if volume {
                ui.text(name).font_medium().muted().w_fill();
                continue;
            }
            let height = style::row_height(ui);
            let (_, row) = ui
                .row()
                .min_h(height)
                .w_fill()
                .items_center()
                .px(12)
                .py(8)
                .rounded(6)
                .bg_surface()
                .gap(10)
                .children_with_response(|ui| {
                    ui.text(i + 1).text_size(13).muted().tabular_nums(true);
                    ui.text(name).w_fill().line_clamp(2);
                    ui.icon(Icon::ChevronRight).size(15);
                    if style::button_target(ui, name, height).clicked() {
                        selected = Some(i);
                    }
                });
            if row.clicked() {
                selected = Some(i);
            }
        }
    });
    if !found {
        ui.text("没有匹配的章节").muted();
    }
    selected
}
fn tab(ui: &mut Ui<'_>, name: &str, active: bool) -> bool {
    let button = ui.button(name);
    if active {
        button.primary().clicked()
    } else {
        button.ghost().clicked()
    }
}
fn tool(ui: &mut Ui<'_>, label: &str, symbol: Icon) -> bool {
    ui.button(label)
        .icon(symbol)
        .icon_only()
        .tooltip(label)
        .aria_label(label)
        .large()
        .ghost()
        .clicked()
}
fn search_box(ui: &mut Ui<'_>, query: &mut String, width: Option<f32>) -> bool {
    let container = ui.row().gap(8).items_center();
    let container = if let Some(width) = width {
        container.w(width)
    } else {
        container.w_fill()
    };
    container.children(|ui| {
        let submitted = ui
            .text_input(query)
            .icon(Icon::Search)
            .w_fill()
            .aria_label("在线搜索")
            .placeholder("在线搜索")
            .submitted();
        let clicked = ui
            .button("搜索")
            .primary()
            .disabled(query.trim().is_empty())
            .clicked();
        if (submitted || clicked) && !query.trim().is_empty() {
            ui.clear_focus();
            true
        } else {
            false
        }
    })
}

fn aspect(raw: &str, k: Kind) -> f32 {
    match raw.trim() {
        "square" => 1.,
        "landscape" | "wide" => 16. / 9.,
        "portrait" | "poster" => 2. / 3.,
        ratio => ratio
            .split_once([':', '/'])
            .and_then(|(x, y)| Some(x.parse::<f32>().ok()? / y.parse::<f32>().ok()?))
            .filter(|r| r.is_finite() && *r > 0.)
            .map(|r| r.clamp(0.5, 2.4))
            .unwrap_or(match k {
                Kind::Music => 1.,
                Kind::Video => 16. / 9.,
                _ => 5. / 7.,
            }),
    }
}
pub(super) fn cover_path(k: Kind, item: &Value) -> Option<String> {
    let endpoint = match k {
        Kind::Video => "poster-proxy",
        Kind::Comic => "image-proxy",
        _ => "cover-proxy",
    };
    let path = format!("/{}/online/{endpoint}", k.as_str());
    let proxy = str_at(item, "proxy_cover_url");
    let relative = proxy.strip_prefix("/api/v1").unwrap_or(proxy);
    if relative.split_once('?').is_some_and(|(p, _)| p == path) {
        return Some(relative.to_owned());
    }
    let raw = str_at(item, "cover_url");
    let url = url::Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let source = encode(str_at(item, "source_id"));
    Some(format!("{path}?url={}&source_id={source}", encode(raw)))
}
#[derive(Default)]
pub(super) struct Covers {
    images: HashMap<String, (Arc<Cover>, String, u64)>,
    tick: u64,
}
impl Covers {
    pub(super) fn inventory(&self, k: Kind) -> Vec<(String, u64)> {
        let prefix = format!("/{}/", k.as_str());
        self.images
            .iter()
            .filter(|(key, _)| key.starts_with(&prefix))
            .filter_map(|(_, (cover, title, _))| {
                Some((
                    title.clone(),
                    cover.bitmap.get()?.as_ref()?.rgba().len() as u64,
                ))
            })
            .collect()
    }
    pub(super) fn clear(&mut self, k: Kind) {
        let prefix = format!("/{}/", k.as_str());
        self.images.retain(|key, _| !key.starts_with(&prefix));
    }
    fn request(&mut self, ui: &Ui<'_>, worker: &Worker, path: String, item: &Value) {
        self.tick = self.tick.wrapping_add(1);
        if self.images.len() >= 96
            && !self.images.contains_key(&path)
            && let Some(key) = self
                .images
                .iter()
                .min_by_key(|(_, i)| i.2)
                .map(|(p, _)| p.clone())
        {
            self.images.remove(&key);
        }
        let (cover, _, tick) = self.images.entry(path.clone()).or_insert_with(|| {
            (
                Arc::new(Cover {
                    path,
                    requested: Default::default(),
                    bitmap: Default::default(),
                }),
                title(item).into(),
                0,
            )
        });
        *tick = self.tick;
        if cover.requested.set(()).is_ok() {
            let _ = worker
                .commands
                .send((Command::Cover(Arc::downgrade(cover)), ui.waker()));
        }
    }
}
fn byline(item: &Value) -> String {
    let who = text(
        item,
        &[
            "author",
            "artist",
            "remarks",
            "year",
            "kind",
            "album",
            "source_name",
        ],
    );
    if let Some(n) = item["track_count"].as_u64()
        && n > 0
    {
        format!("{n} 首 · {who}")
    } else {
        who.into()
    }
}
struct Cards<'a> {
    kind: Kind,
    covers: &'a mut Covers,
    worker: &'a Worker,
}
impl Cards<'_> {
    fn cover(&mut self, ui: &mut Ui<'_>, item: &Value, w: f32, h: f32) {
        let t = ui.theme();
        let colors = [0x334965, 0x7f493f, 0x39584f, 0x665171, 0x68583e, 0x344955];
        let seed = title(item)
            .chars()
            .fold(0usize, |a, c| a.wrapping_mul(31).wrapping_add(c as usize));
        let color = Color::hex(colors[seed % colors.len()]);
        let path = cover_path(self.kind, item);
        let cached = path
            .as_ref()
            .and_then(|p| self.covers.images.get(p))
            .and_then(|(cover, _, _)| cover.bitmap.get());
        let pending = path.is_some() && cached.is_none();
        let (_, hit) = ui
            .stack()
            .size(w, h)
            .rounded(6)
            .overflow_hidden()
            .bg(if pending { t.muted } else { color })
            .children_with_response(|ui| {
                if pending {
                    return;
                }
                if let Some(Some(image)) = cached {
                    let (iw, ih) = image.size();
                    let scale = (w / iw as f32).max(h / ih as f32);
                    let (x, y) = (iw as f32 * scale, ih as f32 * scale);
                    ui.column()
                        .absolute()
                        .left((w - x) * 0.5)
                        .top((h - y) * 0.5)
                        .size(x, y)
                        .children(|ui| {
                            ui.image(image).size(x, y).alt(title(item));
                        });
                } else if w >= 72. {
                    ui.column().fill().center().p(8).gap(8).children(|ui| {
                        ui.text(title(item))
                            .w_fill()
                            .line_clamp(3)
                            .text_align(Align::Center)
                            .text_color(Color::hex(0xfff9e9))
                            .font_semibold()
                            .text_size((w * 0.15).clamp(14., 21.));
                        let who = text(item, &["author", "artist"]);
                        if h >= 120. && !who.is_empty() {
                            ui.text(who)
                                .text_color(Color::hex(0xfff9e9).alpha(0.84))
                                .text_size(12)
                                .w_fill()
                                .text_align(Align::Center)
                                .truncate();
                        }
                    });
                } else {
                    ui.column().fill().center().children(|ui| {
                        ui.icon(crate::native::ui::domain(self.kind).1)
                            .size(20)
                            .text_color(t.surface);
                    });
                }
            });
        let r = hit.rect();
        let (screen_w, screen_h) = ui.window_size();
        if pending && r.h == 0. {
            ui.request_repaint();
        }
        if r.h > 0.
            && r.y + r.h > -80.
            && r.y < screen_h + 140.
            && r.x + r.w > -80.
            && r.x < screen_w + 120.
            && let Some(path) = path
        {
            self.covers.request(ui, self.worker, path, item);
        }
    }
    fn card(
        &mut self,
        ui: &mut Ui<'_>,
        item: &Value,
        width: f32,
        ratio: f32,
        horizontal: bool,
    ) -> bool {
        let h = width / ratio;
        let name = title(item);
        let t = ui.theme();
        let info = byline(item);
        let (target, hit) = if horizontal {
            let height = if width >= 245. { 128. } else { 74. };
            ui.row()
                .w(width)
                .min_h(height)
                .p(8)
                .items_center()
                .gap(12)
                .bg_surface()
                .rounded(8)
                .children_with_response(|ui| {
                    self.cover(
                        ui,
                        item,
                        ((height - 16.) * ratio).min(width * 0.4),
                        height - 16.,
                    );
                    ui.column().w_fill().gap(5).children(|ui| {
                        ui.text(name)
                            .font_medium()
                            .text_size(16)
                            .w_fill()
                            .line_clamp(2);
                        if !info.is_empty() {
                            ui.text(&info).text_size(13).w_fill().muted().truncate();
                        }
                        let desc = text(item, &["intro", "description", "last_chapter"]);
                        if !desc.is_empty() && height > 90. {
                            ui.text(desc).text_size(12).muted().w_fill().line_clamp(2);
                        }
                    });
                    style::button_target(ui, name, height)
                })
        } else {
            ui.column()
                .w(width)
                .gap(4)
                .rounded(6)
                .hover(|s| s.bg(t.muted))
                .children_with_response(|ui| {
                    self.cover(ui, item, width, h);
                    ui.text(name)
                        .text_size(14)
                        .font_medium()
                        .w_fill()
                        .line_clamp(2);
                    if !info.is_empty() {
                        ui.text(info).text_size(12).muted().w_fill().truncate();
                    }
                    style::button_target(ui, name, h + 30.)
                })
        };
        target.clicked() || hit.clicked()
    }
    fn line(&mut self, ui: &mut Ui<'_>, item: &Value, width: f32, ratio: f32) -> bool {
        let height = style::row_height(ui).max(66.);
        let name = title(item);
        let (target, row) = ui
            .row()
            .w(width)
            .min_h(height)
            .items_center()
            .px(8)
            .py(6)
            .gap(10)
            .rounded(6)
            .bg_surface()
            .children_with_response(|ui| {
                self.cover(ui, item, (48. * ratio).clamp(36., 82.), 48.);
                ui.column().w_fill().gap(3).children(|ui| {
                    ui.text(name).font_medium().w_fill().truncate();
                    let desc = byline(item);
                    if !desc.is_empty() {
                        ui.text(desc).muted().text_size(13).w_fill().truncate();
                    }
                });
                ui.icon(
                    if self.kind == Kind::Music && item["item_type"] != "playlist" {
                        Icon::Play
                    } else {
                        Icon::ChevronRight
                    },
                )
                .size(16);
                style::button_target(ui, name, height)
            });
        target.clicked() || row.clicked()
    }
}

pub(super) struct Display<'a, 'b> {
    ui: &'a mut Ui<'b>,
    cards: Cards<'a>,
    width: f32,
    source: Option<&'a Value>,
}
impl<'a, 'b> Display<'a, 'b> {
    pub(super) fn new(
        ui: &'a mut Ui<'b>,
        kind: Kind,
        width: f32,
        covers: &'a mut Covers,
        worker: &'a Worker,
        source: Option<&'a Value>,
    ) -> Self {
        Self {
            ui,
            width,
            source,
            cards: Cards {
                kind,
                covers,
                worker,
            },
        }
    }
    pub(super) fn results(
        &mut self,
        endpoint: &str,
        payload: &Value,
        data: &Value,
    ) -> Option<Action> {
        let k = self.cards.kind;
        let mut action = None;
        let mut count = 0;
        let width = self.width;
        let source_id = text(payload, &["source_id"]);
        for (index, section) in std::iter::once(data)
            .chain(list(data, "sections"))
            .enumerate()
        {
            let items = list(section, "items")
                .iter()
                .chain(list(section, "results"))
                .map(|entry| normalize(k, entry, data))
                .filter(Value::is_object)
                .collect::<Vec<_>>();
            if items.is_empty() {
                continue;
            }
            count += items.len();
            let shape = str_at(section, "cover_aspect");
            let shape = if shape.is_empty() {
                str_at(&items[0], "cover_aspect")
            } else {
                shape
            };
            let ratio = aspect(
                if shape.is_empty() {
                    self.source.map_or("", |s| str_at(s, "cover_aspect"))
                } else {
                    shape
                },
                k,
            );
            let layout = if endpoint == "home" {
                str_at(section, "style")
            } else {
                "grid"
            };
            let name = str_at(section, "title");
            let more = str_at(section, "more_category_id");
            if !name.is_empty() {
                self.ui
                    .row()
                    .w_fill()
                    .min_h(36)
                    .items_center()
                    .children(|ui| {
                        ui.column().w_fill().gap(2).children(|ui| {
                            ui.text(name)
                                .text_size(17)
                                .font_semibold()
                                .w_fill()
                                .truncate();
                            let sub = str_at(section, "subtitle");
                            if !sub.is_empty() {
                                ui.text(sub).muted().text_size(13).w_fill().truncate();
                            }
                        });
                        if !more.is_empty()
                            && ui.button("更多").ghost().icon(Icon::ChevronRight).clicked()
                        {
                            if k == Kind::Music && more.starts_with("playlist:") {
                                let mut playlist = items[0].clone();
                                playlist["track_id"] = json!(more);
                                playlist["item_type"] = json!("playlist");
                                playlist["title"] = json!(name);
                                playlist["artist"] = section["subtitle"].clone();
                                playlist["description"] = section["subtitle"].clone();
                                action = Some(Action::Detail(playlist));
                            } else {
                                action = Some(category(k, source_id, more));
                            }
                        }
                    });
            }
            let cards = &mut self.cards;
            self.ui.key((index, name), |ui| {
                let gap = 12.;
                let mut selected = None;
                if layout == "grid" {
                    let columns = ((width + gap) / if ratio > 1.2 { 172. } else { 116. })
                        .floor()
                        .clamp(2., 9.) as usize;
                    let w = (width - gap * (columns - 1) as f32) / columns as f32;
                    for chunk in items.chunks(columns) {
                        ui.row().gap(gap).items_start().w_fill().children(|ui| {
                            for item in chunk {
                                if cards.card(ui, item, w, ratio, false) {
                                    selected = Some(item);
                                }
                            }
                        });
                    }
                } else if layout == "list" && (k != Kind::Music || items.len() <= 3) {
                    let cols = if width > 600. { 2 } else { 1 };
                    let w = (width - gap * (cols - 1) as f32) / cols as f32;
                    ui.column().w_fill().gap(6).children(|ui| {
                        for chunk in items.chunks(cols) {
                            ui.row().w_fill().gap(gap).children(|ui| {
                                for item in chunk {
                                    if cards.line(ui, item, w, ratio) {
                                        selected = Some(item);
                                    }
                                }
                            });
                        }
                    });
                } else {
                    let banner = layout == "banner";
                    let horizontal = banner && k != Kind::Music && ratio <= 1.2;
                    let w = if horizontal {
                        (width * 0.84).min(360.)
                    } else if banner && k == Kind::Music {
                        (width * 0.45).min(184.)
                    } else if ratio > 1.2 {
                        (width * 0.64).min(268.)
                    } else {
                        (width * 0.31).clamp(100., 148.)
                    };
                    ui.scroll()
                        .flex_row()
                        .w_fill()
                        .gap(gap)
                        .items_start()
                        .pb(8)
                        .scrollbar(Scrollbar::Scroll)
                        .children(|ui| {
                            if layout == "list" {
                                for column in items.chunks(3) {
                                    ui.column().gap(6).children(|ui| {
                                        for item in column {
                                            if cards.line(ui, item, (width * 0.86).min(355.), ratio)
                                            {
                                                selected = Some(item);
                                            }
                                        }
                                    });
                                }
                            } else {
                                for item in &items {
                                    if cards.card(
                                        ui,
                                        item,
                                        w,
                                        if banner && k == Kind::Music {
                                            0.8
                                        } else {
                                            ratio
                                        },
                                        horizontal,
                                    ) {
                                        selected = Some(item);
                                    }
                                }
                            }
                        });
                }
                if let Some(item) = selected {
                    action = Some(
                        if k == Kind::Music && item["item_type"] != "playlist" && endpoint == "home"
                        {
                            Action::Play(title(item).into(), item.clone())
                        } else {
                            Action::Detail(item.clone())
                        },
                    );
                }
            });
        }
        if count == 0 && list(data, "errors").is_empty() {
            self.ui.text("没有匹配的结果").muted();
        }
        for err in list(data, "errors") {
            self.ui
                .text(format!(
                    "{} · {}",
                    str_at(err, "source_name"),
                    text(err, &["error", "message"])
                ))
                .w_fill()
                .muted();
        }
        if endpoint != "home" {
            let page = payload["page"].as_u64().unwrap_or(1);
            self.ui
                .row()
                .w_fill()
                .items_center()
                .justify_between()
                .children(|ui| {
                    for (label, n) in [("上一页", page.saturating_sub(1)), ("下一页", page + 1)]
                    {
                        if ui
                            .button(label)
                            .ghost()
                            .disabled(
                                n == 0
                                    || n > page
                                        && (count == 0
                                            || data["page_count"]
                                                .as_u64()
                                                .is_some_and(|last| n > last)),
                            )
                            .clicked()
                        {
                            let mut body = payload.clone();
                            body["page"] = json!(n);
                            action = Some(Action::Query(endpoint.into(), body));
                        }
                    }
                });
        }
        action
    }
    pub(super) fn summary(&mut self, v: &Value, open: &mut bool) {
        let ratio = aspect(str_at(v, "cover_aspect"), self.cards.kind);
        self.ui
            .row()
            .w_fill()
            .gap(16)
            .items_center()
            .children(|ui| {
                let w = if ratio > 1.3 { 124. } else { 94. };
                self.cards.cover(ui, v, w, w / ratio);
                ui.column().gap(6).w_fill().children(|ui| {
                    ui.text(title(v))
                        .text_size(20)
                        .font_semibold()
                        .w_fill()
                        .line_clamp(3);
                    for label in [
                        byline(v),
                        text(v, &["kind", "type_name", "album"]).to_owned(),
                        str_at(v, "last_chapter").to_owned(),
                    ] {
                        if !label.is_empty() {
                            ui.text(label).text_size(13).w_fill().muted().line_clamp(2);
                        }
                    }
                });
            });
        let intro = text(v, &["intro", "description", "content"]);
        if !intro.is_empty() {
            let description = self.ui.text(intro).w_fill();
            if *open {
                description.selectable();
            } else {
                description.line_clamp(4);
            }
            if (intro.chars().count() > 100 || intro.lines().count() > 4)
                && self
                    .ui
                    .button(if *open {
                        "收起简介"
                    } else {
                        "展开简介"
                    })
                    .ghost()
                    .clicked()
            {
                *open = !*open;
            }
        }
    }
    pub(super) fn playlist(&mut self, v: &Value) -> Option<Action> {
        let mut action = None;
        let page = v["playlist_page"].as_u64().unwrap_or(1);
        let items = list(v, "tracks");
        if items.is_empty() {
            self.ui.text("歌单暂无歌曲").muted();
        }
        for track in items {
            let song = normalize(Kind::Music, track, v);
            if self.cards.line(self.ui, &song, self.width, 1.) {
                action = Some(Action::Play(title(&song).into(), song));
            }
        }
        if page > 1 || items.len() >= 50 {
            self.ui.row().w_fill().justify_between().children(|ui| {
                for (name, n) in [("上一页", page - 1), ("下一页", page + 1)] {
                    if ui
                        .button(name)
                        .disabled(n == 0 || n > page && items.len() < 50)
                        .clicked()
                    {
                        let mut next = v.clone();
                        next["playlist_page"] = json!(n);
                        next.as_object_mut().unwrap().remove("tracks");
                        action = Some(Action::Detail(next));
                    }
                }
            });
        }
        action
    }
}
