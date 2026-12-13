//! Order is edited as a draft of the entire domain, never a filtered subset.
use super::*;
use crate::native::style;

#[derive(Default)]
pub(super) struct Order {
    ids: Vec<String>,
    over: Option<usize>,
}
struct Drag(usize);
fn ids(rows: &[Value]) -> Vec<String> {
    rows.iter().map(|s| str_at(s, "id").to_owned()).collect()
}
impl Order {
    pub(super) fn begin(&mut self, rows: &[Value]) {
        self.ids = ids(rows);
        self.over = None;
    }
    fn relocate(&mut self, from: usize, to: usize) {
        if from != to && from < self.ids.len() && to < self.ids.len() {
            let item = self.ids.remove(from);
            self.ids.insert(to, item);
        }
    }
    pub(super) fn show(
        &mut self,
        ui: &mut Ui<'_>,
        sources: &[Value],
        saving: bool,
    ) -> Option<Action> {
        let t = ui.theme();
        let current = ids(sources);
        // An install may finish while sorting. Keep it without discarding the draft.
        self.ids.retain(|id| current.contains(id));
        for id in &current {
            if !self.ids.contains(id) {
                self.ids.push(id.clone());
            }
        }
        let save = ui.row().w_fill().gap(8).items_center().children(|ui| {
            ui.text("拖动手柄或点箭头调整顺序")
                .muted()
                .text_size(13)
                .w_fill()
                .line_clamp(2);
            ui.button("保存")
                .primary()
                .disabled(self.ids == current || saving)
                .clicked()
        });
        let mut movement = None;
        let last = self.ids.len().saturating_sub(1);
        let over = self.over.take();
        ui.column()
            .w_fill()
            .gap(style::ROW_GAP)
            .disabled(saving)
            .children(|ui| {
                for (i, id) in self.ids.iter().enumerate() {
                    let Some(s) = sources.iter().find(|x| x["id"] == *id) else {
                        continue;
                    };
                    let label = title(s);
                    ui.key(id, |ui| {
                        let (_, row) = ui
                            .row()
                            .w_fill()
                            .min_h(56)
                            .items_center()
                            .gap(4)
                            .px(4)
                            .rounded(6)
                            .bg(if over == Some(i) {
                                t.secondary
                            } else {
                                t.surface
                            })
                            .children_with_response(|ui| {
                                let handle = ui
                                    .button("拖动排序")
                                    .icon(Icon::GripVertical)
                                    .icon_only()
                                    .aria_label(format!("移动{label}"))
                                    .large()
                                    .ghost()
                                    .response();
                                ui.grab(&handle);
                                if ui.drag_source(&handle, || Drag(i)) {
                                    ui.drag_preview(|ui| {
                                        ui.row()
                                            .items_center()
                                            .px(12)
                                            .py(10)
                                            .rounded(6)
                                            .bg(t.secondary)
                                            .children(|ui| {
                                                ui.text(label)
                                                    .text_color(t.secondary_foreground)
                                                    .truncate();
                                            });
                                    });
                                }
                                ui.column().w_fill().gap(2).children(|ui| {
                                    ui.text(label).font_medium().w_fill().truncate();
                                    if s["enabled"] != true {
                                        ui.text("已停用").text_size(12).muted();
                                    }
                                });
                                for (name, icon, to) in [
                                    ("上移", Icon::ArrowUp, i.saturating_sub(1)),
                                    ("下移", Icon::ArrowDown, (i + 1).min(last)),
                                ] {
                                    if ui
                                        .button(name)
                                        .icon(icon)
                                        .icon_only()
                                        .aria_label(format!("{label}{name}"))
                                        .tooltip(name)
                                        .large()
                                        .ghost()
                                        .disabled(to == i)
                                        .clicked()
                                    {
                                        movement = Some((i, to));
                                    }
                                }
                                let more = ui
                                    .button("更多")
                                    .icon(Icon::More)
                                    .icon_only()
                                    .large()
                                    .ghost()
                                    .aria_label(format!("{label}排序选项"))
                                    .response();
                                ui.dropdown_menu(&more).children(|ui| {
                                    if ui.menu_item("置顶").disabled(i == 0).clicked() {
                                        movement = Some((i, 0));
                                    }
                                    if ui.menu_item("置底").disabled(i == last).clicked() {
                                        movement = Some((i, last));
                                    }
                                });
                            });
                        let mut drop = ui.drop_target::<Drag>(&row);
                        if drop.hovered() {
                            self.over = Some(i);
                        }
                        if let Some(Drag(from)) = drop.drop() {
                            movement = Some((from, i));
                        }
                    });
                }
            });
        if let Some((i, to)) = movement {
            self.relocate(i, to);
            ui.request_repaint();
        }
        save.then(|| Action::Reorder(self.ids.clone()))
    }
}

pub(super) fn apply(rows: &mut Value, ordered: &[String]) {
    // Preserve newer settings, enable flags and newly installed plugins.
    if let Some(rows) = rows.as_array_mut() {
        let positions: std::collections::HashMap<_, _> = ordered
            .iter()
            .enumerate()
            .map(|(i, id)| (id.as_str(), i))
            .collect();
        rows.sort_by_key(|s| {
            positions
                .get(str_at(s, "id"))
                .copied()
                .unwrap_or(usize::MAX)
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn draft_includes_disabled_sources_and_merges_concurrent_changes() {
        let mut rows =
            json!([{"id":"a","enabled":true},{"id":"b","enabled":false},{"id":"c","enabled":true}]);
        let mut order = Order::default();
        order.begin(rows.as_array().unwrap());
        order.relocate(2, 0);
        order.relocate(0, 1);
        assert_eq!(order.ids, ["a", "c", "b"]);
        rows[0]["enabled"] = json!(false);
        rows.as_array_mut().unwrap().push(json!({"id":"new"}));
        apply(&mut rows, &order.ids);
        assert_eq!(ids(rows.as_array().unwrap()), ["a", "c", "b", "new"]);
        assert_eq!(rows[0]["enabled"], false);
    }
}
