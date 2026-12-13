use super::*;
use crate::app_config::AppConfigStore;
use anyhow::{Result, ensure};
use std::path::Path;
use xmedia_core::infra::media_root::ManagedMediaRoot;

#[cfg(any(target_os = "android", target_os = "ios", test))]
fn tree_label(tree: &str) -> String {
    let Some(id) = tree.split_once("/tree/").map(|(_, id)| id) else {
        return "系统文件夹".into();
    };
    let decoded = url::form_urlencoded::parse(format!("id={id}").as_bytes())
        .next()
        .map(|(_, v)| v.into_owned())
        .unwrap_or_default();
    decoded
        .strip_prefix("primary:")
        .map(|s| format!("设备存储 / {s}"))
        .unwrap_or(decoded)
}
pub(super) struct Storage {
    pub complete: bool,
    current: String,
    path: String,
    #[cfg(any(target_os = "android", target_os = "ios"))]
    roots: Vec<(String, String)>,
    #[cfg(any(target_os = "android", target_os = "ios"))]
    folder: String,
}
impl Storage {
    pub(super) fn load(
        data: &Path,
        #[cfg(target_os = "android")] android: &cpui::AndroidApp,
    ) -> Self {
        let config = AppConfigStore::open(data.join("app_config.json"));
        let current = config.storage_dir().unwrap_or_default();
        #[cfg(target_os = "ios")]
        let available = {
            unsafe extern "C" {
                fn xmedia_restore_folder(path: *const std::ffi::c_char) -> bool;
            }
            std::ffi::CString::new(current.as_str()).is_ok_and(|path| {
                // The NUL-terminated path lives through the synchronous UIKit call.
                unsafe { xmedia_restore_folder(path.as_ptr()) }
            })
        };
        #[cfg(any(target_os = "android", target_os = "ios"))]
        let roots = {
            let mut choices = vec![
                (String::new(), "应用默认目录".to_string()),
                (
                    data.to_string_lossy().into_owned(),
                    "应用内部存储".to_string(),
                ),
            ];
            #[cfg(target_os = "android")]
            for (index, path) in picker::paths(android, "storageRoots")
                .unwrap_or_default()
                .into_iter()
                .enumerate()
            {
                choices.push((
                    path.to_string_lossy().into_owned(),
                    if index == 0 {
                        "设备存储".into()
                    } else {
                        format!("存储卡 {index}")
                    },
                ));
            }
            #[cfg(target_os = "ios")]
            if let Some(home) = std::env::var_os("HOME") {
                choices.push((
                    PathBuf::from(home)
                        .join("Documents")
                        .to_string_lossy()
                        .into_owned(),
                    "我的 iPhone 或 iPad".into(),
                ));
            }
            choices
        };
        #[allow(unused_mut)]
        let mut state = Self {
            complete: config.onboarding_completed(),
            path: current.clone(),
            current,
            #[cfg(any(target_os = "android", target_os = "ios"))]
            roots,
            #[cfg(any(target_os = "android", target_os = "ios"))]
            folder: String::new(),
        };
        #[cfg(any(target_os = "android", target_os = "ios"))]
        state.split_directory();
        #[cfg(target_os = "ios")]
        if !available {
            state.complete = false;
            state.path.clear();
            state.folder.clear();
        }
        state
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    fn split_directory(&mut self) {
        self.folder.clear();
        self.path = self.current.clone();
        self.roots.retain(|(_, label)| label != "当前目录");
        if self.roots.iter().any(|(root, _)| root == &self.current) {
            return;
        }
        let path = Path::new(&self.current);
        if let Some((base, _)) = self
            .roots
            .iter()
            .find(|(base, _)| !base.is_empty() && path.parent() == Some(Path::new(base)))
        {
            self.path = base.clone();
            self.folder = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
        } else {
            self.roots.push((self.current.clone(), "当前目录".into()));
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    pub(super) fn picked(&mut self, path: String) {
        self.folder.clear();
        self.path = path;
        self.roots.retain(|(_, label)| label != "当前目录");
        if !self.roots.iter().any(|(base, _)| base == &self.path) {
            self.roots.push((self.path.clone(), "当前目录".into()));
        }
    }
    fn selected(&self) -> Result<String> {
        #[cfg(target_os = "android")]
        if self.path.starts_with("content://") {
            return Ok(self.path.clone());
        }
        #[cfg(any(target_os = "android", target_os = "ios"))]
        if !self.path.is_empty() && !self.folder.trim().is_empty() {
            let name = self.folder.trim();
            ensure!(
                !matches!(name, "." | "..") && !name.contains(['/', '\\', '\0']),
                "文件夹名不能含路径分隔符"
            );
            return Ok(Path::new(&self.path)
                .join(name)
                .to_string_lossy()
                .into_owned());
        }
        let path = self.path.trim();
        ensure!(
            path.is_empty() || Path::new(path).is_absolute(),
            "请选择有效的绝对路径"
        );
        Ok(path.into())
    }
    pub(super) fn discard(&mut self) {
        self.path = self.current.clone();
        #[cfg(any(target_os = "ios", target_os = "android"))]
        self.split_directory();
    }
    pub(super) fn saved(&mut self) {
        if let Ok(dir) = self.selected() {
            self.current = dir.clone();
            self.path = dir;
        }
        #[cfg(any(target_os = "android", target_os = "ios"))]
        self.split_directory();
    }
    fn finish(&mut self, root: &Path, style: &style::Style) -> Result<()> {
        let path = self.selected()?;
        let custom = (!path.is_empty()).then_some(path);
        if !cfg!(target_os = "android")
            || !custom
                .as_deref()
                .is_some_and(|p| p.starts_with("content://"))
        {
            ManagedMediaRoot::new(root).set_custom_root(custom.as_ref().map(PathBuf::from))?;
        }
        style.persist(root)?;
        AppConfigStore::open(root.join("app_config.json"))
            .set_onboarding_completed(true, Some(custom))?;
        self.saved();
        self.complete = true;
        Ok(())
    }
    fn directory(
        &mut self,
        ui: &mut Ui<'_>,
        #[cfg(target_os = "android")] android: &cpui::AndroidApp,
    ) {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            if let Some(file) = ui.file_dialog_result("media-dir").and_then(|f| f.first()) {
                self.path = file.to_string_lossy().into_owned();
            }
            ui.row().w_fill().gap(8).items_center().children(|ui| {
                ui.text_input(&mut self.path)
                    .aria_label("媒体目录")
                    .placeholder("应用默认目录")
                    .w_fill();
                if ui.button("选择").icon(Icon::FolderOpen).clicked() {
                    ui.show_file_dialog("media-dir", cpui::FileDialog::open_folder());
                }
            });
            if !self.path.is_empty() && ui.button("使用默认目录").ghost().clicked() {
                self.path.clear();
            }
        }
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            ui.row().w_fill().gap(8).items_center().children(|ui| {
                if ui
                    .select(&mut self.path, &self.roots)
                    .aria_label("存储位置")
                    .w_fill()
                    .changed()
                {
                    self.folder = if self.path.is_empty()
                        || self.path == self.current
                        || self.path.starts_with("content://")
                    {
                        String::new()
                    } else {
                        "XMedia".into()
                    };
                }
                if ui
                    .button("选择")
                    .icon(Icon::FolderOpen)
                    .aria_label("从系统文件管理器选择文件夹")
                    .clicked()
                {
                    ui.clear_focus();
                    #[cfg(target_os = "android")]
                    if picker::pick_folder(android).is_err() {
                        ui.toast("无法打开系统文件管理器").danger();
                    }
                    #[cfg(target_os = "ios")]
                    picker::pick_folder();
                }
            });
            if self.path.starts_with("content://") {
                let label = tree_label(&self.path);
                ui.text(label).w_fill().text_size(14).line_clamp(2);
                ui.text("新导入的文件会写到这里，应用另保留一份本机副本。")
                    .w_fill()
                    .text_size(13)
                    .muted();
            } else if !self.path.is_empty() {
                ui.text_input(&mut self.folder)
                    .aria_label("文件夹名")
                    .placeholder("文件夹名（可选）")
                    .icon(Icon::Folder)
                    .w_fill();
            }
        }
        if (self.complete || cfg!(target_os = "ios"))
            && !self.path.starts_with("content://")
            && let Ok(path) = self.selected()
            && !path.is_empty()
        {
            ui.text(path).text_size(13).muted().selectable().w_fill();
        }
    }
}
impl Library {
    pub(super) fn welcome(&mut self, ui: &mut Ui<'_>) {
        let t = ui.theme();
        let (w, h) = ui.window_size();
        let width = (w - 48.).clamp(210., 448.);
        ui.column().fill().bg(t.background).children(|ui| {
            ui.scroll().fill().children(|ui| {
                ui.column()
                    .w_fill()
                    .items_center()
                    .pt(((h - 440.) * 0.38).clamp(20., 184.))
                    .pb(28)
                    .children(|ui| {
                        ui.column().w(width).gap(16).children(|ui| {
                            ui.row().gap(12).items_center().children(|ui| {
                                ui.image(&self.logo).size(40, 40);
                                ui.text("初始设置").text_size(24).font_semibold();
                            });
                            ui.column().w_fill().pt(12).gap(8).children(|ui| {
                                ui.text("主题").font_medium();
                                let old = self.style.clone();
                                self.style.theme_selector(ui);
                                if self.style != old {
                                    self.style.preview(ui);
                                }
                            });
                            ui.column().w_fill().gap(8).children(|ui| {
                                ui.text("媒体目录").font_medium();
                                self.storage.directory(
                                    ui,
                                    #[cfg(target_os = "android")]
                                    &self.android,
                                );
                            });
                            if !self.error.is_empty() {
                                ui.text(&self.error).text_color(t.danger).w_fill();
                            }
                            ui.column().w_fill().pt(12).children(|ui| {
                                if ui.button("开始使用").w_fill().large().primary().clicked() {
                                    ui.clear_focus();
                                    self.error.clear();
                                    match self.storage.finish(&self.data, &self.style) {
                                        Ok(()) => ui.request_repaint(),
                                        Err(e) => self.error = format!("保存失败 · {e}"),
                                    }
                                }
                            });
                        });
                    });
            });
        });
    }
    pub(super) fn storage_page(&mut self, ui: &mut Ui<'_>) {
        ui.column()
            .w_fill()
            .gap(10)
            .disabled(self.busy)
            .children(|ui| {
                ui.text("媒体目录").font_medium();
                self.storage.directory(
                    ui,
                    #[cfg(target_os = "android")]
                    &self.android,
                );
                if !self.storage.path.starts_with("content://") {
                    ui.text("仅影响新导入的文件").muted().text_size(13);
                }
                let selected = self.storage.selected();
                if ui
                    .button("保存")
                    .w_fill()
                    .primary()
                    .disabled(
                        self.busy || selected.as_ref().is_ok_and(|s| *s == self.storage.current),
                    )
                    .clicked()
                {
                    match selected {
                        Ok(path) => self.send(ui, Task::Storage(path)),
                        Err(e) => self.error = e.to_string(),
                    }
                }
            });
    }
    pub(super) fn appearance_page(&mut self, ui: &mut Ui<'_>) {
        let pick = ui.key(self.menu_generation, |ui| {
            self.style
                .show(ui, &self.data, &mut self.logo, &mut self.fonts)
        });
        self.menu_open |= self.fonts.open;
        if pick && !self.busy {
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            ui.show_file_dialog(
                "font",
                cpui::FileDialog::open_file().filter("字体", &["otf", "ttf", "ttc"]),
            );
            #[cfg(target_os = "android")]
            if let Err(e) = picker::pick(ui.waker(), &self.android, true) {
                self.error = e.to_string();
            }
            #[cfg(target_os = "ios")]
            picker::pick(ui.waker(), true);
        }
    }
}
#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod tests {
    use super::*;
    #[test]
    fn tree_path_is_for_display_only() {
        assert_eq!(
            tree_label(
                "content://com.android.externalstorage.documents/tree/primary%3ADocuments%2FXMedia"
            ),
            "设备存储 / Documents/XMedia"
        );
    }
    #[test]
    fn onboarding_only_completes_with_a_writable_directory() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut s = Storage::load(root);
        assert!(!s.complete);
        s.path = "relative".into();
        assert!(s.finish(root, &Default::default()).is_err());
        assert!(!Storage::load(root).complete);
        let path = root.join("media");
        s.path = path.display().to_string();
        s.finish(root, &Default::default()).unwrap();
        let next = Storage::load(root);
        assert!(next.complete);
        assert_eq!(next.path, s.path);
        assert!(path.is_dir());
    }
}
