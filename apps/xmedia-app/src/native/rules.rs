//! Reading rules are local to a library account. Original files and stored locators stay intact.
use super::{Chapter, Page, document::Block};
use anyhow::{Result, ensure};
use cpui::{Color, Ui};
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::path::Path;
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Serialize, Deserialize, Default)]
pub enum Mode {
    #[default]
    Replace,
    Title,
    Dictionary,
    Highlight,
}
impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Replace => "替换净化",
            Self::Title => "TXT 目录规则",
            Self::Dictionary => "字典规则",
            Self::Highlight => "高亮标签",
        }
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
struct Rule {
    mode: Mode,
    pattern: String,
    value: String,
    regex: bool,
    enabled: bool,
}
impl Rule {
    fn compile(&self) -> Result<Regex> {
        ensure!(
            !self.pattern.trim().is_empty() && self.pattern.len() <= 2048,
            "匹配内容不能为空，最长 2048 字节"
        );
        let pattern = if self.regex {
            self.pattern.clone()
        } else {
            regex::escape(&self.pattern)
        };
        let rx = RegexBuilder::new(&pattern).size_limit(512 * 1024).build()?;
        ensure!(!rx.is_match(""), "规则不能匹配空文本");
        Ok(rx)
    }
}
#[derive(Default)]
pub struct Rules {
    rows: Vec<Rule>,
    editor: Option<(Option<usize>, Rule)>,
    sample: String,
    confirm: Option<usize>,
}
impl Rules {
    pub fn load(path: &Path) -> Self {
        Self {
            rows: std::fs::read(path)
                .ok()
                .and_then(|v| serde_json::from_slice(&v).ok())
                .unwrap_or_default(),
            ..Self::default()
        }
    }
    pub fn reset(&mut self) {
        self.editor = None;
        self.confirm = None;
        self.sample.clear();
    }
    pub fn active(&self) -> Active {
        Active(
            self.rows
                .iter()
                .filter(|r| r.enabled)
                .filter_map(|r| Some((r.clone(), r.compile().ok()?)))
                .collect(),
        )
    }
    pub fn show(&mut self, ui: &mut Ui<'_>, mode: Mode, path: &Path) -> Result<()> {
        let mut changed = false;
        if mode == Mode::Title {
            ui.text("调整现有 TXT 章节的显示名称，不修改原始章节位置。")
                .muted()
                .w_fill();
        }
        if let Some((index, draft)) = &mut self.editor {
            ui.text_input(&mut draft.pattern)
                .placeholder("匹配文字或正则表达式")
                .w_fill();
            super::style::switch(ui, "正则表达式", &mut draft.regex);
            if mode != Mode::Highlight {
                ui.text_input(&mut draft.value)
                    .placeholder(if mode == Mode::Dictionary {
                        "释义"
                    } else {
                        "替换内容，留空表示移除"
                    })
                    .w_fill();
            }
            ui.text_input(&mut self.sample)
                .placeholder("输入示例文字预览")
                .w_fill();
            if !self.sample.is_empty()
                && let Ok(rx) = draft.compile()
            {
                let preview = if matches!(mode, Mode::Replace | Mode::Title) {
                    rewrite(&self.sample, draft, &rx)
                } else {
                    format!("匹配 {} 处", rx.find_iter(&self.sample).count())
                };
                ui.text(preview).w_fill().muted();
            }
            let (mut save, mut cancel) = (false, false);
            ui.row().gap(8).children(|ui| {
                save = ui.button("保存").primary().clicked();
                cancel = ui.button("取消").clicked();
            });
            if save {
                draft.compile()?;
                ensure!(draft.value.len() <= 2048, "替换内容过长");
                if let Some(idx) = index {
                    self.rows[*idx] = draft.clone();
                } else {
                    self.rows.push(draft.clone());
                }
                changed = true;
            }
            if save || cancel {
                self.reset();
            }
        } else {
            if ui
                .button("新建规则")
                .icon(cpui::IconName::Plus)
                .primary()
                .clicked()
            {
                self.editor = Some((
                    None,
                    Rule {
                        mode,
                        enabled: true,
                        ..Default::default()
                    },
                ));
            }
            let mut remove = None;
            for (i, row) in self
                .rows
                .iter_mut()
                .enumerate()
                .filter(|(_, r)| r.mode == mode)
            {
                ui.row().items_center().gap(6).w_fill().children(|ui| {
                    if ui.button(&row.pattern).ghost().w_fill().clicked() {
                        self.editor = Some((Some(i), row.clone()));
                    }
                    changed |= ui.switch(&mut row.enabled, "").aria_label("启用").changed();
                    if ui
                        .button(if self.confirm == Some(i) {
                            "确认删除"
                        } else {
                            "删除"
                        })
                        .ghost()
                        .clicked()
                    {
                        if self.confirm == Some(i) {
                            remove = Some(i);
                        } else {
                            self.confirm = Some(i);
                        }
                    }
                });
            }
            if let Some(idx) = remove {
                self.rows.remove(idx);
                self.confirm = None;
                changed = true;
            }
        }
        if changed {
            crate::atomic_fs::write_private_file_atomic(path, &serde_json::to_vec(&self.rows)?)?;
        }
        Ok(())
    }
}
fn rewrite(s: &str, r: &Rule, rx: &Regex) -> String {
    let mut result = String::new();
    let mut end = 0;
    for cap in rx.captures_iter(s).take(4096) {
        let m = cap.get(0).unwrap();
        result.push_str(&s[end..m.start()]);
        if r.regex {
            cap.expand(&r.value, &mut result);
        } else {
            result.push_str(&r.value);
        }
        end = m.end();
        if result.len() > s.len().saturating_add(256 * 1024) {
            return s.to_owned();
        }
    }
    result.push_str(&s[end..]);
    result
}
#[derive(Default, Clone)]
pub struct Active(Vec<(Rule, Regex)>);
impl Active {
    fn replace(&self, s: &mut String, mode: Mode) {
        for (rule, rx) in &self.0 {
            if rule.mode == mode && rx.is_match(s) {
                *s = rewrite(s, rule, rx);
            }
        }
    }
    pub fn titles(&self, chapters: &mut [Chapter]) {
        for chapter in chapters {
            let mut title = chapter.title.clone();
            self.replace(&mut title, Mode::Title);
            if !title.trim().is_empty() {
                chapter.title = title;
            }
        }
    }
    pub fn clean(&self, page: &mut Page) {
        match page {
            Page::Text(s) => self.replace(s, Mode::Replace),
            Page::Document(parts) => {
                for part in parts {
                    match part {
                        Block::Text(s) | Block::Quote(s) | Block::Heading(s) => {
                            self.replace(s, Mode::Replace)
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    pub fn annotated(
        &self,
        ui: &mut Ui<'_>,
        text: &str,
        size: f32,
        height: f32,
        ink: Color,
        select_text: bool,
    ) -> bool {
        let mut matches = vec![];
        for (i, (rule, rx)) in self.0.iter().enumerate() {
            if matches!(rule.mode, Mode::Highlight | Mode::Dictionary) {
                for m in rx.find_iter(text).take(128) {
                    if !m.is_empty() {
                        matches.push((m.start(), m.end(), i));
                    }
                }
            }
        }
        if matches.is_empty() {
            return false;
        }
        matches.sort_unstable();
        let tint = ui.theme().accent.alpha(0.22);
        let clicked = ui
            .rich_text(|t| {
                let mut end = 0;
                for (a, b, i) in matches {
                    if a < end {
                        continue;
                    }
                    if a > end {
                        t.text(&text[end..a]);
                    }
                    if self.0[i].0.mode == Mode::Dictionary {
                        t.link(&text[a..b], i);
                    } else {
                        t.text(&text[a..b]).bg(tint);
                    }
                    end = b;
                }
                if end < text.len() {
                    t.text(&text[end..]);
                }
            })
            .text_color(ink)
            .text_size(size)
            .line_height(height)
            .w_fill();
        let clicked = if select_text {
            clicked.selectable()
        } else {
            clicked
        }
        .clicked_key();
        if let Some(i) = clicked {
            ui.toast(&self.0[i].0.value);
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cleanup_does_not_change_the_original_toc() {
        let rules = Rules {
            rows: vec![
                Rule {
                    pattern: "广告".into(),
                    enabled: true,
                    ..Default::default()
                },
                Rule {
                    pattern: "第([0-9]+)章".into(),
                    value: "章节 $1".into(),
                    mode: Mode::Title,
                    enabled: true,
                    regex: true,
                },
            ],
            ..Default::default()
        }
        .active();
        let mut text = Page::Text("广告正文".into());
        rules.clean(&mut text);
        assert!(matches!(text,Page::Text(t) if t=="正文"));
        let mut chapters = [Chapter {
            title: "第3章".into(),
            section: super::super::Section::Text(2),
        }];
        rules.titles(&mut chapters);
        assert_eq!(chapters[0].title, "章节 3");
        assert!(matches!(
            chapters[0].section,
            super::super::Section::Text(2)
        ));
    }
}
