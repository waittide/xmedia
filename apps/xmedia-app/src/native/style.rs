use super::{client::Kind, theme};
use crate::app_icon::AppIconVariant;
use cpui::IconName as Icon;
use cpui::{Appearance, Bitmap, Color, FontSpec, Options, Ui};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

// Preserve CPUI button semantics, focus rings and keyboard activation for
// compound controls with custom icon/label layouts. The link draws no fill.
pub(super) fn button_target(ui: &mut Ui<'_>, name: &str, height: f32) -> cpui::Response {
    let mut t = ui.theme();
    t.control_height = height;
    ui.with_theme(t, |ui| {
        ui.column()
            .absolute()
            .top(0)
            .left(0)
            .w_fill()
            .children(|ui| ui.button("").link().w_fill().aria_label(name).response())
    })
}

pub(super) const ROW_GAP: i32 = 2;
pub(super) const RAIL_START: f32 = 720.;
// CPUI sheets can extend under system navigation, even when the root is inset.
pub(super) const SHEET_BOTTOM: i32 = if cfg!(any(target_os = "android", target_os = "ios")) {
    56
} else {
    12
};
pub(super) fn row_height(ui: &Ui<'_>) -> f32 {
    let base = if cfg!(any(target_os = "ios", target_os = "android")) || ui.window_size().0 < 1200.
    {
        54.0_f32
    } else {
        46.
    };
    base.max(ui.theme().font_size * 1.6 + 16.)
}
pub(super) fn switch(ui: &mut Ui<'_>, label: &str, value: &mut bool) -> bool {
    let mut changed = false;
    let height = row_height(ui);
    let (_, hit) = ui
        .row()
        .w_fill()
        .min_h(height)
        .px(12)
        .items_center()
        .gap(8)
        .rounded(5)
        .bg_surface()
        .children_with_response(|ui| {
            ui.text(label).w_fill().line_clamp(2);
            changed = ui.switch(value, "").aria_label(label).changed();
        });
    if hit.clicked() && !changed {
        *value = !*value;
        changed = true;
    }
    changed
}
fn choice<V: Clone + PartialEq, T: std::fmt::Display>(
    ui: &mut Ui<'_>,
    label: &str,
    selected: &mut V,
    options: &[(V, T)],
) -> bool {
    let height = row_height(ui);
    let (w, h) = ui.window_size();
    let t = ui.theme();
    let label_width = (label.chars().count() as f32 * t.font_size + 14.).max(80.);
    let width = (w - 72. - label_width).clamp(108., 240.);
    let name = options
        .iter()
        .find(|(v, _)| v == selected)
        .map(|(_, text)| text.to_string())
        .unwrap_or_else(|| "跟随系统".into());
    let mut is_open = false;
    ui.row()
        .w_fill()
        .min_h(height)
        .px(12)
        .py(4)
        .items_center()
        .gap(8)
        .rounded(5)
        .bg_surface()
        .children(|ui| {
            ui.text(label).w_fill().line_clamp(2);
            let anchor = ui
                .row()
                .w(width)
                .min_h(height - 8.)
                .gap(6)
                .items_center()
                .rounded(5)
                .hover(|s| s.bg(t.muted))
                .children(|ui| {
                    ui.text(&name)
                        .text_color(t.muted_foreground)
                        .text_align(cpui::Align::End)
                        .w_fill()
                        .truncate();
                    ui.icon(Icon::ChevronDown)
                        .size(16)
                        .text_color(t.muted_foreground);
                    button_target(ui, &format!("{label}，{name}"), height - 8.)
                });
            let row = t.row_height.max(t.font_size * 1.5);
            let rows = ((h * 0.42).clamp(110., 360.) / row).floor().max(2.);
            let dropdown_h = (options.len() as f32).min(rows) * row;
            let popup = ui
                .popover(&anchor)
                .align(cpui::Align::End)
                .w((w - 48.).clamp(160., 320.))
                .children(|ui| {
                    ui.scroll().w_fill().h(dropdown_h).children(|ui| {
                        ui.column().w_fill().children(|ui| {
                            for (value, text) in options {
                                if ui.menu_item(text).checked(value == selected).clicked() {
                                    *selected = value.clone();
                                    ui.close_popover();
                                }
                            }
                        });
                    });
                });
            is_open = popup.is_some();
        });
    is_open
}
#[derive(Default)]
pub(super) struct Fonts {
    choices: Vec<(String, String)>,
    pub(super) open: bool,
    loading: Option<std::sync::mpsc::Receiver<Vec<(String, String)>>>,
}
impl Fonts {
    fn scan(root: &Path) -> Vec<(String, String)> {
        let mut choices = vec![(String::new(), "跟随系统".into())];
        let dir = root.join("native_fonts");
        if let Ok(entries) = std::fs::read_dir(dir) {
            let mut files = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && supported(p))
                .collect::<Vec<_>>();
            files.sort();
            for file in files {
                let name = file.file_stem().unwrap_or_default().to_string_lossy();
                let display = name.split_once('-').map_or(name.as_ref(), |(_, s)| s);
                choices.push((
                    file.to_string_lossy().into_owned(),
                    format!("导入 · {display}"),
                ));
            }
        }
        choices.extend(
            cpui_render::installed_fonts()
                .iter()
                .map(|font| (font.name.clone(), font.name.clone())),
        );
        choices
    }
    pub fn update(&mut self, ui: &mut Ui<'_>, root: &Path) {
        if self.choices.is_empty() && self.loading.is_none() {
            let root = root.to_path_buf();
            let (tx, rx) = std::sync::mpsc::channel();
            let wake = ui.waker();
            self.loading = Some(rx);
            std::thread::spawn(move || {
                let _ = tx.send(Self::scan(&root));
                wake.wake();
            });
        }
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Ok(choices) => {
                    self.choices = choices;
                    self.loading = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.loading = None;
                    self.choices.push((String::new(), "跟随系统".into()));
                }
                _ => (),
            }
        }
    }
}
fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc"))
}
pub(super) fn import_font(root: &Path, file: &Path) -> anyhow::Result<PathBuf> {
    use sha2::{Digest, Sha256};
    anyhow::ensure!(supported(file), "请选择 TTF、OTF 或 TTC 字体");
    anyhow::ensure!(
        std::fs::metadata(file)?.len() <= 64 * 1024 * 1024,
        "字体文件超过 64 MiB"
    );
    FontSpec::Path(file.into())
        .check()
        .map_err(|_| anyhow::anyhow!("无法读取此字体"))?;
    let bytes = std::fs::read(file)?;
    let digest = hex::encode(Sha256::digest(&bytes));
    let dir = root.join("native_fonts");
    std::fs::create_dir_all(&dir)?;
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let dest = dir.join(format!("{}-{name}", &digest[..12]));
    crate::atomic_fs::write_private_file_atomic(&dest, &bytes)?;
    Ok(dest)
}

#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Clone)]
#[serde(default)]
pub struct Style {
    mode: u8,
    palette: u8,
    icon: AppIconVariant,
    pub(super) font: String,
    pub(super) nav_labels: u8,
    pub(super) flat_navigation: bool,
    compact: bool,
    pub list: bool,
    pub reverse: bool,
    pub columns: usize,
    pub two_lines: bool,
    pub hide_badges: bool,
    pub last_kind: Option<Kind>,
}
impl Style {
    pub fn load(data: &Path) -> Self {
        let mut style: Self = std::fs::read(data.join("native_style.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        // iOS can move the application container when installing an update.
        let path = Path::new(&style.font);
        if path.is_absolute() && !path.is_file() {
            let local = data
                .join("native_fonts")
                .join(path.file_name().unwrap_or_default());
            style.font = if local.is_file() {
                local.to_string_lossy().into_owned()
            } else {
                String::new()
            };
        }
        style
    }
    pub(super) fn appearance(&self) -> Appearance {
        match self.mode {
            1 => Appearance::Light,
            2 => Appearance::Dark,
            _ => Appearance::System,
        }
    }
    pub(super) fn colors(&self, dark: bool) -> cpui::Theme {
        let pair = match self.palette {
            1 => (0x3057b7, 0xa4bbff),
            2 => (0x7e43a0, 0xd3a3ff),
            3 => (0x9b422e, 0xffb39a),
            4 => (0x56681f, 0xc6d887),
            5 => (0x086b61, 0x65dfcc),
            6 => (0x675096, 0xd0bcff),
            _ => (0x485e96, 0xb1c6ff),
        };
        let mut t = theme(dark).with_accent(Color::hex(if dark { pair.1 } else { pair.0 }));
        if self.palette != 0 {
            t.secondary = t.accent.alpha(if dark { 0.21 } else { 0.14 });
            t.secondary_foreground = t.accent;
        }
        if self.compact && !cfg!(any(target_os = "ios", target_os = "android")) {
            t.compact()
        } else {
            t
        }
    }
    pub fn logo(&self) -> Bitmap {
        Bitmap::from_png(self.icon.desktop_png_bytes()).expect("packaged application icon")
    }
    pub fn configure(&self, options: Options) -> Options {
        let options = options
            .text_scale(cpui::TextScale::System)
            .appearance(self.appearance())
            .themes(self.colors(false), self.colors(true))
            .icon(self.logo());
        let font = self.font.trim();
        if font.is_empty() || (Path::new(font).is_absolute() && !Path::new(font).is_file()) {
            options
        } else if Path::new(font).is_absolute() {
            options.font(FontSpec::Path(font.into()))
        } else {
            options.font(FontSpec::Name(font.into()))
        }
    }
    pub fn toggle(&mut self, ui: &mut Ui<'_>, data: &Path) {
        self.mode = if ui.theme().is_dark() { 1 } else { 2 };
        self.apply(ui, data);
    }
    fn apply(&self, ui: &mut Ui<'_>, data: &Path) {
        ui.set_themes(self.colors(false), self.colors(true));
        ui.set_appearance(self.appearance());
        if let Err(e) = self.persist(data) {
            ui.toast(format!("保存外观失败 · {e}")).danger();
        }
    }
    pub fn persist(&self, data: &Path) -> anyhow::Result<()> {
        crate::atomic_fs::write_private_file_atomic(
            &data.join("native_style.json"),
            &serde_json::to_vec(self)?,
        )?;
        Ok(())
    }
    pub(super) fn theme_selector(&mut self, ui: &mut Ui<'_>) {
        ui.segmented(&mut self.mode)
            .w_fill()
            .large()
            .aria_label("主题")
            .children(|group| {
                group.item(0, "系统");
                group.item(1, "浅色");
                group.item(2, "深色");
            });
    }
    pub(super) fn preview(&self, ui: &mut Ui<'_>) {
        ui.set_themes(self.colors(false), self.colors(true));
        ui.set_appearance(self.appearance());
    }
    pub(super) fn show(
        &mut self,
        ui: &mut Ui<'_>,
        data: &Path,
        logo: &mut Bitmap,
        fonts: &mut Fonts,
    ) -> bool {
        fonts.update(ui, data);
        fonts.open = false;
        let before = self.clone();
        fonts.open |= choice(
            ui,
            "主题",
            &mut self.mode,
            &[(0, "跟随系统"), (1, "浅色"), (2, "深色")],
        );
        fonts.open |= choice(
            ui,
            "强调色",
            &mut self.palette,
            &[
                (0, "靛蓝"),
                (6, "鸢尾"),
                (5, "海松"),
                (1, "钴蓝"),
                (2, "紫藤"),
                (3, "陶土"),
                (4, "橄榄"),
            ],
        );
        fonts.open |= choice(
            ui,
            "图标",
            &mut self.icon,
            &[
                (AppIconVariant::Cobalt, "钴蓝"),
                (AppIconVariant::Porcelain, "白瓷"),
                (AppIconVariant::Obsidian, "黑曜"),
                (AppIconVariant::Monolith, "岩石"),
            ],
        );
        fonts.open |= choice(
            ui,
            "导航文字",
            &mut self.nav_labels,
            &[(0, "始终显示"), (1, "仅选中时"), (2, "隐藏")],
        );
        let mut pill = !self.flat_navigation;
        switch(ui, "胶囊导航", &mut pill);
        self.flat_navigation = !pill;
        if !cfg!(any(target_os = "ios", target_os = "android")) {
            switch(ui, "紧凑控件", &mut self.compact);
        }
        switch(ui, "列表视图", &mut self.list);
        if fonts.choices.is_empty() {
            ui.text("正在读取字体…").muted();
        } else {
            fonts.open |= choice(ui, "字体", &mut self.font, &fonts.choices);
        }
        let pick = ui
            .button("导入字体")
            .icon(Icon::FileFont)
            .w_fill()
            .clicked();
        if before != *self {
            if before.icon != self.icon {
                *logo = self.logo();
            }
            if before.font != self.font {
                ui.toast("重启应用后使用所选字体");
            }
            self.apply(ui, data);
        }
        pick
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn font_import_rejects_non_fonts_and_preserves_the_source() {
        let d = tempfile::tempdir().unwrap();
        let bad = d.path().join("invalid.ttf");
        std::fs::write(&bad, b"not a font").unwrap();
        assert!(import_font(d.path(), &bad).is_err());
        assert!(bad.exists());
        assert!(!d.path().join("native_fonts").exists());
        assert!(supported(Path::new("MyFont.OTF")));
        assert!(supported(Path::new("中文.ttc")));
        let opts = Style::default().configure(Options::new("test"));
        assert!(opts.fonts.ui.is_empty());
        assert_eq!(opts.text_scale, cpui::TextScale::System);
    }
    #[test]
    fn text_contrast_on_navigation_and_surfaces() {
        fn luminance(c: Color) -> f32 {
            let linear = |v: f32| {
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            linear(c.r) * 0.2126 + linear(c.g) * 0.7152 + linear(c.b) * 0.0722
        }
        for dark in [false, true] {
            let t = Style::default().colors(dark);
            for (fg, bg) in [
                (t.foreground, t.background),
                (t.muted_foreground, t.surface),
                (t.accent, t.secondary),
                (t.accent_foreground, t.accent),
            ] {
                let a = luminance(fg);
                let b = luminance(bg);
                assert!(
                    (a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5,
                    "{fg:?} / {bg:?}"
                );
            }
        }
    }
    #[test]
    fn style_round_trip() {
        let d = tempfile::tempdir().unwrap();
        let style = Style {
            palette: 2,
            mode: 1,
            compact: true,
            nav_labels: 2,
            flat_navigation: true,
            ..Default::default()
        };
        style.persist(d.path()).unwrap();
        assert_eq!(style, Style::load(d.path()));
    }
}
