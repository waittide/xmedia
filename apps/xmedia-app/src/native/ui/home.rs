use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;

// The same book ID on a different server must never inherit a local user's history.
pub(super) fn state_path(root: &Path, source: &str, kind: Kind, feature: &str) -> PathBuf {
    let key = hex::encode(Sha256::digest(source.as_bytes()));
    root.join(format!("native_{feature}_{}_{key}.json", kind.as_str()))
}
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Journal {
    pub(super) searches: Vec<String>,
    pub(super) goal: i32,
    #[serde(deserialize_with = "read_modules")]
    pub(super) modules: [bool; 3],
    daily: BTreeMap<String, u64>,
    #[serde(skip)]
    last: Option<Duration>,
    #[serde(skip)]
    unflushed: u64,
    #[serde(skip)]
    pub(super) recent: usize,
    #[serde(skip)]
    path: PathBuf,
}
fn read_modules<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[bool; 3], D::Error> {
    let old = Vec::<bool>::deserialize(d)?;
    Ok(std::array::from_fn(|i| old.get(i).copied().unwrap_or(true)))
}
impl Default for Journal {
    fn default() -> Self {
        Self {
            searches: vec![],
            goal: 30,
            modules: [true; 3],
            daily: Default::default(),
            last: None,
            unflushed: 0,
            recent: 0,
            path: Default::default(),
        }
    }
}
impl Journal {
    pub(super) fn load(root: &Path, source: &str, kind: Kind) -> Self {
        let path = state_path(root, source, kind, "activity");
        let mut journal: Self = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        journal.path = path;
        journal.goal = journal.goal.clamp(1, 1440);
        journal
    }
    pub(super) fn save(&mut self) -> anyhow::Result<()> {
        crate::atomic_fs::write_private_file_atomic(&self.path, &serde_json::to_vec(self)?)?;
        self.unflushed = 0;
        Ok(())
    }
    pub(super) fn search(&mut self, query: &str) -> anyhow::Result<()> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(());
        }
        self.searches.retain(|s| s != q);
        self.searches.insert(0, q.chars().take(256).collect());
        self.searches.truncate(30);
        self.save()
    }
    pub(super) fn tick(&mut self, now: Duration, active: bool) -> anyhow::Result<()> {
        if !active {
            self.last = None;
            if self.unflushed != 0 {
                self.save()?;
            }
            return Ok(());
        }
        let Some(last) = self.last else {
            self.last = Some(now);
            return Ok(());
        };
        let elapsed = now.saturating_sub(last).as_secs();
        if elapsed == 0 {
            return Ok(());
        }
        // A suspended app must not credit time spent away from the reader.
        if elapsed > 15 {
            self.last = Some(now);
            return Ok(());
        }
        self.last = Some(last + Duration::from_secs(elapsed));
        *self.daily.entry(today()).or_default() += elapsed;
        self.unflushed += elapsed;
        if self.unflushed >= 30 {
            self.save()?;
        }
        Ok(())
    }
}
fn today() -> String {
    chrono::Local::now().date_naive().to_string()
}
fn activity(kind: Kind) -> &'static str {
    match kind {
        Kind::Music => "收听",
        Kind::Video => "观看",
        _ => "阅读",
    }
}
fn meter(ui: &mut Ui<'_>, minutes: u64, goal: i32, width: f32) {
    let t = ui.theme();
    let diameter = (width - 60.).clamp(144., 246.);
    let radius = diameter / 2. - 9.;
    ui.stack()
        .size(diameter, diameter / 2. + 10.)
        .children(|ui| {
            ui.canvas(diameter, diameter / 2. + 10.).paint(|p| {
                for (fraction, tint) in [
                    (1., t.border),
                    ((minutes as f32 / goal as f32).min(1.), t.accent),
                ] {
                    if fraction <= 0. {
                        continue;
                    }
                    let mut arc = cpui::Path::new();
                    let pi = std::f32::consts::PI;
                    arc.arc(
                        (diameter / 2., diameter / 2.),
                        radius,
                        pi,
                        pi + fraction * pi,
                    );
                    p.stroke_path(
                        &arc,
                        cpui::StrokeStyle::new(13.).cap(cpui::LineCap::Round),
                        tint,
                    );
                }
            });
            ui.column()
                .absolute()
                .bottom(4)
                .w(diameter)
                .items_center()
                .gap(4)
                .children(|ui| {
                    ui.text(format!("{minutes} / {goal}"))
                        .font_semibold()
                        .text_size(26);
                    ui.text("分钟").text_size(13).muted();
                });
        });
}
impl Library {
    pub(super) fn records(&mut self, ui: &mut Ui<'_>) {
        let verb = activity(self.kind());
        ui.text(format!(
            "本机累计{verb} {} 分钟",
            self.journal.daily.values().sum::<u64>() / 60
        ))
        .font_medium()
        .text_size(18);
        if ui.button("查看作品历史").icon(Icon::History).clicked() {
            self.navigate(ui, Tab::Library);
            self.sort = 2;
            return;
        }
        let peak = self
            .journal
            .daily
            .values()
            .copied()
            .max()
            .unwrap_or(1)
            .max(1);
        if self.journal.daily.is_empty() {
            ui.text("暂无使用记录").muted();
        }
        for (day, seconds) in self.journal.daily.iter().rev() {
            ui.row().w_fill().items_center().gap(12).children(|ui| {
                ui.text(day).text_size(13);
                ui.progress(*seconds as f64 / peak as f64).w_fill();
                ui.text(format!("{} 分 {} 秒", seconds / 60, seconds % 60))
                    .text_size(13);
            });
        }
    }
    pub(super) fn scope_changed(&mut self) {
        if let Err(e) = self.journal.tick(Duration::ZERO, false) {
            self.error = e.to_string();
        }
        self.journal = Journal::load(&self.data, &self.source, self.kind());
        self.marks = Default::default();
        self.rules =
            rules::Rules::load(&state_path(&self.data, &self.source, self.kind(), "rules"));
    }
    pub(super) fn home(&mut self, ui: &mut Ui<'_>, width: f32) {
        let kind = self.kind();
        let verb = activity(kind);
        let t = ui.theme();
        let enabled = self.journal.modules;
        if !enabled.contains(&true) {
            ui.text("点击右上角的设置选择首页模块").muted();
        }
        let mut recent: Vec<_> = self
            .items
            .iter()
            .filter(|i| {
                i.kind == kind
                    && (i.last_active.is_some()
                        || !i.history.is_empty()
                        || i.resume.is_some()
                        || i.position > 0)
            })
            .collect();
        recent.sort_by(|a, b| (b.last_active, &b.history).cmp(&(a.last_active, &a.history)));
        let count = recent.len();
        let mut cursor = self.journal.recent.min(count.saturating_sub(1));
        let mut open = None;
        if enabled[0] {
            ui.column()
                .w_fill()
                .rounded(8)
                .bg(t.surface)
                .p(16)
                .gap(12)
                .children(|ui| {
                    ui.row().items_center().w_fill().children(|ui| {
                        ui.text(format!("最近{verb}")).text_size(16).font_medium();
                        ui.spacer();
                        if count > 1 {
                            if ui
                                .button("上一项")
                                .icon(Icon::ChevronLeft)
                                .icon_only()
                                .ghost()
                                .small()
                                .clicked()
                            {
                                cursor = (cursor + count - 1) % count;
                            }
                            ui.text(format!("{} / {count}", cursor + 1))
                                .text_size(12)
                                .muted();
                            if ui
                                .button("下一项")
                                .icon(Icon::ChevronRight)
                                .icon_only()
                                .ghost()
                                .small()
                                .clicked()
                            {
                                cursor = (cursor + 1) % count;
                            }
                        }
                    });
                    if let Some(&item) = recent.get(cursor) {
                        self.request_cover(ui, item);
                        let (_, hit) = ui
                            .row()
                            .items_center()
                            .w_fill()
                            .gap(16)
                            .children_with_response(|ui| {
                                let (w, h) = match kind {
                                    Kind::Music => (92., 92.),
                                    Kind::Video => (106., 64.),
                                    _ => (82., 115.),
                                };
                                self.art.draw(ui, item, w, h, false);
                                ui.column().w_fill().gap(7).children(|ui| {
                                    ui.text(&item.title)
                                        .text_size(17)
                                        .font_medium()
                                        .w_fill()
                                        .line_clamp(2);
                                    ui.text(&item.detail)
                                        .text_size(13)
                                        .w_fill()
                                        .muted()
                                        .truncate();
                                    if let Some(v) = item.fraction {
                                        ui.progress(f64::from(v)).w_fill();
                                    }
                                    ui.text(format!("继续{verb}  ›"))
                                        .text_size(14)
                                        .text_color(t.accent);
                                });
                            });
                        if hit.clicked() {
                            open = Some(item.clone());
                        }
                    } else {
                        ui.row().h(115).w_fill().center().children(|ui| {
                            ui.text(format!("暂无{verb}记录")).muted();
                        });
                    }
                });
        }
        self.journal.recent = cursor;
        if enabled[1] {
            let total = self.journal.daily.values().sum::<u64>();
            let unit = match kind {
                Kind::Music => "首",
                Kind::Video => "部",
                _ => "本",
            };
            ui.row().gap(12).w_fill().children(|ui| {
                for (icon, label, value) in [
                    (
                        Icon::Layers,
                        format!("累计{verb}"),
                        format!("{count} {unit}"),
                    ),
                    (
                        Icon::Clock,
                        format!("本机{verb}时长"),
                        format!("{} 分钟", total / 60),
                    ),
                ] {
                    ui.row()
                        .p(14)
                        .rounded(8)
                        .bg(t.surface)
                        .items_center()
                        .gap(10)
                        .w_fill()
                        .children(|ui| {
                            ui.icon(icon).size(20).text_color(t.accent);
                            ui.column().w_fill().gap(4).children(|ui| {
                                ui.text(label).text_size(12).muted().w_fill().truncate();
                                ui.text(value).font_medium();
                            });
                        });
                }
            });
        }
        if enabled[2] {
            ui.column()
                .rounded(8)
                .w_fill()
                .bg(t.surface)
                .p(16)
                .gap(12)
                .items_center()
                .children(|ui| {
                    ui.row().w_fill().items_center().gap(8).children(|ui| {
                        ui.icon(Icon::Timer).size(20).text_color(t.accent);
                        ui.text(format!("今日{verb}目标"))
                            .text_size(16)
                            .font_medium();
                        ui.spacer();
                        if shell::toolbar_icon(ui, "设定目标", Icon::Edit).clicked() {
                            ui.open_dialog("goal");
                        }
                    });
                    meter(
                        ui,
                        self.journal.daily.get(&today()).copied().unwrap_or(0) / 60,
                        self.journal.goal,
                        width,
                    );
                });
        }
        if let Some(item) = open {
            self.open_item(ui, item, shelf::Action::Resume);
        }
        let before = (self.journal.modules, self.journal.goal);
        let side = if ui.window_size().0 < style::RAIL_START {
            cpui::Side::Bottom
        } else {
            cpui::Side::Right
        };
        ui.sheet("goal")
            .side(side)
            .size(280)
            .title(format!("设定每日{verb}目标"))
            .children(|ui| {
                ui.text(format!("{} 分钟", self.journal.goal));
                ui.slider(&mut self.journal.goal, 1..=240).w_fill();
                if ui.button("完成").primary().clicked() {
                    ui.close_dialog("goal");
                }
            });
        ui.sheet("modules")
            .side(side)
            .size(360)
            .title("首页模块")
            .children(|ui| {
                ui.scroll().fill().children(|ui| {
                    ui.column()
                        .w_fill()
                        .gap(style::ROW_GAP)
                        .pb(style::SHEET_BOTTOM)
                        .children(|ui| {
                            for (i, label) in ["最近使用", "统计", "每日目标"].iter().enumerate()
                            {
                                style::switch(ui, label, &mut self.journal.modules[i]);
                            }
                            if ui.button("完成").primary().clicked() {
                                ui.close_dialog("modules");
                            }
                        })
                });
            });
        if before != (self.journal.modules, self.journal.goal)
            && let Err(e) = self.journal.save()
        {
            self.error = e.to_string();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn previous_dashboard_keeps_goal_and_three_remaining_switches() {
        let state: Journal =
            serde_json::from_str(r#"{"modules":[false,true,false,true],"goal":45}"#).unwrap();
        assert_eq!(state.modules, [false, true, false]);
        assert_eq!(state.goal, 45);
    }
    #[test]
    fn usage_excludes_suspension_and_separates_accounts() {
        let root = tempfile::tempdir().unwrap();
        let mut j = Journal::load(root.path(), "A", Kind::Book);
        for secs in [1, 11, 600, 605] {
            j.tick(Duration::from_secs(secs), true).unwrap();
        }
        j.tick(Duration::from_secs(606), false).unwrap();
        for word in ["星空", "海", "星空"] {
            j.search(word).unwrap();
        }
        let a = Journal::load(root.path(), "A", Kind::Book);
        assert_eq!(a.daily.values().sum::<u64>(), 15);
        assert_eq!(a.searches, ["星空", "海"]);
        assert!(Journal::load(root.path(), "B", Kind::Book).daily.is_empty());
        assert!(
            Journal::load(root.path(), "A", Kind::Comic)
                .searches
                .is_empty()
        );
    }
}
