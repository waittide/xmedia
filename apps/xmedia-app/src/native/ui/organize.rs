use super::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Default)]
pub(super) struct Selection {
    pub(super) active: bool,
    pub(super) management: bool,
    pub(super) cache_only: bool,
    confirm: HashSet<Uuid>,
    query: String,
    ids: HashSet<Uuid>,
    pub(super) report: String,
    limit: usize,
}
#[derive(Serialize, Deserialize)]
struct ListEntry {
    id: Uuid,
    title: String,
    detail: String,
}
#[derive(Serialize, Deserialize)]
struct BookList {
    kind: Kind,
    items: Vec<ListEntry>,
}
fn export(kind: Kind, items: impl Iterator<Item = ListEntry>) -> anyhow::Result<String> {
    Ok(serde_json::to_string_pretty(&BookList {
        kind,
        items: items.collect(),
    })?)
}
fn read_list(kind: Kind, items: &[Item], text: &str) -> anyhow::Result<Selection> {
    anyhow::ensure!(text.len() < 4 * 1024 * 1024, "清单文件过大");
    let list: BookList = serde_json::from_str(text)
        .map_err(|_| anyhow::anyhow!("请先复制 XMedia 导出的 JSON 清单"))?;
    anyhow::ensure!(list.kind == kind, "请先切换到清单对应的媒体类型");
    let mut out = Selection {
        active: true,
        ..Default::default()
    };
    let n = list.items.len();
    for entry in list.items {
        if let Some(found) = items.iter().find(|i| i.kind == kind && i.id == entry.id) {
            out.ids.insert(found.id);
            continue;
        }
        let mut candidates = items
            .iter()
            .filter(|i| i.kind == kind && i.title == entry.title && i.detail == entry.detail);
        if let Some(one) = candidates.next()
            && candidates.next().is_none()
        {
            out.ids.insert(one.id);
        }
    }
    out.report = format!("已匹配 {} / {n} 项，确认后可新建分组", out.ids.len());
    Ok(out)
}
impl Library {
    pub(super) fn copy_list(&self, ui: &mut Ui<'_>) {
        let kind = self.kind();
        let rows = self
            .items
            .iter()
            .filter(|i| {
                i.kind == kind && (!self.selection.active || self.selection.ids.contains(&i.id))
            })
            .map(|i| ListEntry {
                id: i.id,
                title: i.title.clone(),
                detail: i.detail.clone(),
            });
        match export(kind, rows) {
            Ok(json) => {
                ui.copy_text(json);
                ui.toast("清单已复制，可在另一台设备导入").success();
            }
            Err(e) => {
                ui.toast(e.to_string()).danger();
            }
        }
    }
    pub(super) fn paste_list(&mut self, ui: &mut Ui<'_>) {
        match read_list(
            self.kind(),
            &self.items,
            ui.clipboard_text().as_deref().unwrap_or_default(),
        ) {
            Ok(selected) => self.selection = selected,
            Err(e) => self.error = e.to_string(),
        }
    }
    pub(super) fn select_items(&mut self, ui: &mut Ui<'_>) {
        let kind = self.kind();
        let selected = &mut self.selection;
        ui.text_input(&mut selected.query)
            .icon(Icon::Search)
            .placeholder("筛选作品")
            .w_fill();
        let query = selected.query.trim().to_lowercase();
        let matching: Vec<_> = self
            .items
            .iter()
            .filter(|i| {
                i.kind == kind
                    && (!selected.cache_only || i.online)
                    && (query.is_empty()
                        || i.title.to_lowercase().contains(&query)
                        || i.detail.to_lowercase().contains(&query))
            })
            .collect();
        ui.row().items_center().gap(4).w_fill().children(|ui| {
            ui.text(format!("已选 {} 项", selected.ids.len())).w_fill();
            if ui.button("全选").ghost().clicked() {
                selected.ids.extend(matching.iter().map(|i| i.id));
            }
            if ui.button("反选").ghost().clicked() {
                for i in &matching {
                    if !selected.ids.remove(&i.id) {
                        selected.ids.insert(i.id);
                    }
                }
            }
            if ui.button("清空").ghost().clicked() {
                selected.ids.clear();
            }
        });
        if !selected.report.is_empty() {
            ui.text(&selected.report).w_fill().text_size(13).muted();
        }
        let mut action = None;
        if selected.management {
            ui.row().gap(8).w_fill().children(|ui| {
                for (n, name) in ["批量收藏", "取消收藏", "删除所选"].iter().enumerate()
                {
                    if ui
                        .button(name)
                        .w_fill()
                        .disabled(selected.ids.is_empty() || self.busy)
                        .clicked()
                    {
                        if n == 2 {
                            selected.confirm = selected.ids.clone();
                        } else {
                            action = Some(n + 3);
                        }
                    }
                }
            });
            if !selected.confirm.is_empty() && selected.ids == selected.confirm {
                ui.text(format!(
                    "确认删除这 {} 个作品？托管文件及关联记录也可能被删除。",
                    selected.confirm.len()
                ))
                .w_fill();
                ui.row().gap(8).children(|ui| {
                    if ui.button("确认删除").danger().disabled(self.busy).clicked() {
                        action = Some(5);
                    }
                    if ui.button("取消").clicked() {
                        selected.confirm.clear();
                    }
                });
            } else {
                selected.confirm.clear();
            }
        }
        ui.row().w_fill().gap(6).children(|ui| {
            for (n, name) in ["新建分组", "导出清单", "离线缓存"].iter().enumerate() {
                if selected.cache_only && n != 2 {
                    continue;
                }
                if ui
                    .button(name)
                    .w_fill()
                    .disabled(
                        selected.ids.is_empty()
                            || self.busy
                            || (n == 2 && self.downloads.contains_key(&kind)),
                    )
                    .clicked()
                {
                    action = Some(n);
                }
            }
        });
        if selected.cache_only && matching.is_empty() {
            ui.text("暂无可缓存的在线作品").muted();
        }
        let mut remove = None;
        for item in matching.iter().take(selected.limit + 80) {
            let mut on = selected.ids.contains(&item.id);
            ui.row().w_fill().items_center().children(|ui| {
                if ui.checkbox(&mut on, "").changed() {
                    if on {
                        selected.ids.insert(item.id);
                    } else {
                        selected.ids.remove(&item.id);
                    }
                }
                let (_, hit) = ui
                    .column()
                    .w_fill()
                    .px(10)
                    .gap(4)
                    .children_with_response(|ui| {
                        ui.text(&item.title).w_fill().truncate();
                        ui.text(&item.detail)
                            .w_fill()
                            .truncate()
                            .muted()
                            .text_size(12);
                    });
                if hit.clicked() && !selected.ids.remove(&item.id) {
                    selected.ids.insert(item.id);
                }
                if !selected.cache_only
                    && ui
                        .button(if item.favorite {
                            "取消收藏"
                        } else {
                            "收藏"
                        })
                        .ghost()
                        .disabled(self.busy)
                        .clicked()
                {
                    remove = Some((*item).clone());
                }
            });
        }
        if matching.len() > selected.limit + 80 && ui.button("显示更多").clicked() {
            selected.limit += 80;
        }
        if let Some(item) = remove {
            self.send(ui, Task::Favorite(item));
            return;
        }
        if let Some(action) = action {
            let items: Vec<_> = self
                .items
                .iter()
                .filter(|i| self.selection.ids.contains(&i.id))
                .collect();
            match action {
                0 => {
                    let ids = items.iter().map(|i| i.id).collect();
                    self.collections.begin_group(ids);
                    self.selection = Default::default();
                }
                1 => self.copy_list(ui),
                3..=5 => {
                    let change = match action {
                        3 => Some(true),
                        4 => Some(false),
                        _ => None,
                    };
                    let batch = items
                        .into_iter()
                        .filter(|item| change.is_none_or(|v| v != item.favorite))
                        .cloned()
                        .collect::<Vec<_>>();
                    self.selection.confirm.clear();
                    if !batch.is_empty() {
                        self.send(ui, Task::Batch(batch, change));
                    } else {
                        self.selection.report = "所选作品已经是该状态".into();
                    }
                }
                _ => {
                    let ids: Vec<_> = items.iter().filter(|i| i.online).map(|i| i.id).collect();
                    if ids.is_empty() {
                        self.selection.report = "选中的作品均为本地内容".into();
                    } else {
                        self.send(ui, Task::CacheMany(ids));
                    }
                }
            }
        }
    }
    pub(super) fn layout_options(&mut self, ui: &mut Ui<'_>) {
        let old = self.style.clone();
        let before = self.sort;
        let side = if ui.window_size().0 < style::RAIL_START {
            cpui::Side::Bottom
        } else {
            cpui::Side::Right
        };
        ui.sheet("shelf-layout")
            .side(side)
            .size(if side == cpui::Side::Bottom { 480 } else { 380 })
            .children(|ui| {
                ui.scroll().fill().children(|ui| {
                    ui.column()
                        .w_fill()
                        .gap(style::ROW_GAP)
                        .pb(style::SHEET_BOTTOM)
                        .children(|ui| {
                            ui.row().w_fill().items_center().children(|ui| {
                                ui.heading("布局设置");
                                ui.spacer();
                                if ui.button("完成").ghost().clicked() {
                                    ui.close_dialog("shelf-layout");
                                }
                            });
                            ui.select(
                                &mut self.sort,
                                &[
                                    (0, "最近入库"),
                                    (1, "标题"),
                                    (2, "历史记录"),
                                    (3, "最近使用"),
                                ],
                            )
                            .aria_label("排序")
                            .w_fill();
                            style::switch(ui, "反向排序", &mut self.style.reverse);
                            ui.segmented(&mut self.style.list)
                                .aria_label("布局模式")
                                .w_fill()
                                .children(|options| {
                                    options.item(false, "网格").icon(Icon::Table);
                                    options.item(true, "列表").icon(Icon::List);
                                });
                            if !self.style.list {
                                ui.select(
                                    &mut self.style.columns,
                                    &[
                                        (0, "自动列数"),
                                        (2, "两列"),
                                        (3, "三列"),
                                        (4, "四列"),
                                        (5, "五列"),
                                        (6, "六列"),
                                    ],
                                )
                                .aria_label("网格列数")
                                .w_fill();
                                style::switch(ui, "双行标题", &mut self.style.two_lines);
                            }
                            style::switch(ui, "隐藏角标", &mut self.style.hide_badges);
                        });
                });
            });
        if old != self.style || before != self.sort {
            self.page = 0;
            if let Err(e) = self.style.persist(&self.data) {
                self.error = e.to_string();
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipboard_import_matches_unique_metadata_without_modifying_library() {
        let id = Uuid::new_v4();
        let item = Item::parse(
            Kind::Book,
            &serde_json::json!({"id":id,"metadata":{"title":"Title"}}),
        )
        .unwrap();
        let list = export(
            Kind::Book,
            std::iter::once(ListEntry {
                id: Uuid::new_v4(),
                title: item.title.clone(),
                detail: item.detail.clone(),
            }),
        )
        .unwrap();
        assert!(read_list(Kind::Music, &[], &list).is_err());
        let state = read_list(Kind::Book, &[item], &list).unwrap();
        assert!(state.ids.contains(&id));
    }
}
