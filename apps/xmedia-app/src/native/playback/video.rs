//! Comments stay beside the video on wide screens and below it on phones.
use super::{Color, Icon, Kind, Playback, Player, Ui, Worker};
use crate::native::{
    Pending,
    connections::{list, str_at},
    discussion::{Comments, Target, post},
};
use cpui::{Font, Sizing};
use serde_json::{Value, json};

struct Line {
    start: u64,
    mode: u8,
    color: Color,
    text: String,
}
impl Line {
    fn parse(v: &Value) -> Option<Self> {
        let start = v["anchor_ms"].as_u64().or_else(|| v["time_ms"].as_u64())?;
        let text = str_at(v, "text")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if text.is_empty() {
            return None;
        }
        let mode = match str_at(v, "mode") {
            "top" => 1,
            "bottom" => 2,
            _ => 0,
        };
        let rgb =
            u32::from_str_radix(str_at(v, "color").trim_start_matches('#'), 16).unwrap_or(0xffffff);
        Some(Self {
            start,
            mode,
            color: Color::hex(rgb),
            text: text.chars().take(160).collect(),
        })
    }
}
#[derive(Default)]
pub(super) struct Video {
    target: Option<Target>,
    viewport: (f32, f32),
    comments: Comments,
    lines: Vec<Line>,
    fetch: Vec<Pending<Value>>,
    send: Option<Pending<Value>>,
    loaded: bool,
    hidden: bool,
    draft: String,
    mode: u8,
    color: u8,
    opacity: f32,
    area: f32,
    size: f32,
    error: String,
}
impl Playback {
    pub(super) fn video_for(p: &Player) -> Video {
        let source = p.metadata.source.as_ref();
        let sub = source
            .map(|v| str_at(v, "play_url").to_owned())
            .unwrap_or_default();
        let target = Target::new(Kind::Video, p.media_id, source, sub);
        let mut video = Video {
            opacity: 0.9,
            area: 0.6,
            size: 18.,
            ..Video::default()
        };
        if let Some(t) = target {
            video.comments.open(t.clone(), String::new(), String::new());
            video.target = Some(t);
        }
        video
    }
}
impl Video {
    fn load(&mut self, ui: &Ui<'_>, worker: &Worker, id: Option<uuid::Uuid>) {
        self.loaded = true;
        self.error.clear();
        self.fetch.clear();
        self.lines.clear();
        let Some(t) = &self.target else { return };
        let path = format!("/interactions/danmaku?{}", t.query());
        self.fetch
            .push(worker.background(ui.waker(), move |c| async move { c.json(&path).await }));
        if let Some(data) = t.plugin.clone() {
            self.fetch
                .push(worker.background(ui.waker(), move |c| async move {
                    post(&c, "/video/online/danmaku", data).await
                }));
        }
        if let Some(id) = id {
            self.fetch
                .push(worker.background(ui.waker(), move |c| async move {
                    c.json(&format!("/video/videos/{id}/danmaku")).await
                }));
        }
    }
    fn poll(&mut self, ui: &mut Ui<'_>) {
        let mut dirty = false;
        self.fetch.retain(|q| {
            let Some(result) = q.poll() else { return true };
            match result {
                Ok(v) => {
                    self.lines
                        .extend(list(&v, "items").iter().take(50000).filter_map(Line::parse));
                    dirty = true;
                }
                Err(e) => self.error = e.to_string(),
            }
            false
        });
        if let Some(result) = self.send.as_ref().and_then(Pending::poll) {
            self.send = None;
            match result {
                Ok(v) => {
                    self.draft.clear();
                    self.hidden = false;
                    self.lines.extend(Line::parse(&v));
                    dirty = true;
                    ui.toast("弹幕已发送");
                }
                Err(e) => {
                    ui.toast(e.to_string()).danger();
                }
            }
        }
        if dirty {
            self.lines.sort_by_key(|l| l.start);
        }
    }
    fn overlay(&self, ui: &mut Ui<'_>, ms: u64) {
        if self.hidden || self.lines.is_empty() {
            return;
        }
        let end = self.lines.partition_point(|l| l.start <= ms);
        let begin = self.lines[..end]
            .partition_point(|l| l.start < ms.saturating_sub(7800))
            .max(end.saturating_sub(256));
        let motion = ui.theme().motion > 0.;
        ui.column()
            .absolute()
            .left(0)
            .top(0)
            .fill()
            .overflow_hidden()
            .children(|ui| {
                ui.canvas(Sizing::FILL, Sizing::FILL)
                    .pointer_events_none()
                    .paint(|p| {
                        let (w, h) = p.size();
                        let step = self.size + 7.;
                        let lanes = ((h * self.area / step) as usize).clamp(1, 24);
                        let font = Font::ui(self.size).bold();
                        let mut occupied = [f32::NEG_INFINITY; 24];
                        for (index, l) in self.lines[begin..end].iter().enumerate() {
                            let age = ms - l.start;
                            let moving = motion && l.mode == 0;
                            if !moving && age > 4000 {
                                continue;
                            }
                            let width = p.measure(font, &l.text);
                            let x = if moving {
                                w - (w + width) * age as f32 / 7800.
                            } else {
                                ((w - width) / 2.).max(0.)
                            };
                            let lane = (begin + index) % lanes;
                            if occupied[lane] > x {
                                continue;
                            }
                            occupied[lane] = x + width + 12.;
                            let y = if l.mode == 2 {
                                h - ((lane + 1) as f32) * step
                            } else {
                                lane as f32 * step + 3.
                            };
                            p.text(
                                font,
                                (x + 1., y + 1.),
                                &l.text,
                                Color::hex(0).alpha(self.opacity),
                            );
                            p.text(font, (x, y), &l.text, l.color.alpha(self.opacity));
                        }
                    });
            });
    }
    fn compose(&mut self, ui: &mut Ui<'_>, worker: &Worker, ms: u64, id: Option<uuid::Uuid>) {
        let busy = self.send.is_some();
        ui.scroll().fill().children(|ui| {
            ui.column().w_fill().gap(8).children(|ui| {
                ui.row().w_fill().items_center().gap(6).children(|ui| {
                    let submit = ui
                        .text_input(&mut self.draft)
                        .placeholder("发一条弹幕…")
                        .aria_label("弹幕内容")
                        .w_fill()
                        .disabled(busy)
                        .submitted();
                    if (ui
                        .button("发送")
                        .primary()
                        .disabled(busy || self.draft.trim().is_empty())
                        .clicked()
                        || submit)
                        && !busy
                        && !self.draft.trim().is_empty()
                        && let Some(target) = &self.target
                    {
                        let mut data = target.payload();
                        data["anchor_ms"] = json!(ms);
                        data["text"] = json!(self.draft.trim());
                        data["mode"] = json!(["scroll", "top", "bottom"][self.mode as usize]);
                        data["color"] = json!(
                            ["#FFFFFF", "#FFD65C", "#70E1FF", "#FF9FA6"][self.color as usize]
                        );
                        self.send = Some(worker.background(ui.waker(), move |c| async move {
                            post(&c, "/interactions/danmaku", data).await
                        }));
                        ui.clear_focus();
                    }
                });
                ui.row().w_fill().gap(8).children(|ui| {
                    ui.select(&mut self.mode, &[(0, "滚动"), (1, "顶部"), (2, "底部")])
                        .w_fill();
                    ui.select(
                        &mut self.color,
                        &[(0, "白色"), (1, "金色"), (2, "蓝色"), (3, "粉色")],
                    )
                    .w_fill();
                });
                for (label, value, min, max) in [
                    ("不透明度", &mut self.opacity, 0.25, 1.),
                    ("显示区域", &mut self.area, 0.2, 1.),
                    ("字号", &mut self.size, 12., 32.),
                ] {
                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                        ui.text(label).w(80);
                        ui.slider(value, min..=max).aria_label(label).w_fill();
                    });
                }
                if !self.error.is_empty() {
                    ui.text(&self.error).w_fill().muted();
                }
                if ui
                    .button(format!("重新加载 · {} 条", self.lines.len()))
                    .disabled(busy || !self.fetch.is_empty())
                    .ghost()
                    .clicked()
                {
                    self.load(ui, worker, id);
                }
            });
        });
    }
    pub(super) fn show(
        &mut self,
        ui: &mut Ui<'_>,
        worker: &Worker,
        p: &mut Player,
        ms: u64,
        panel: &mut u8,
    ) -> Result<(), String> {
        if !self.loaded {
            self.load(ui, worker, p.media_id);
        }
        self.poll(ui);
        let frame = p.frame()?;
        let (w, h) = ui.window_size();
        let wide = w >= 760. || w > h * 1.3;
        let split = matches!(*panel, 3 | 4);
        let side = (w * 0.4).clamp(260., 410.);
        let width = (w - 28. - if split && wide { side + 8. } else { 0. }).max(1.);
        let height = if !wide && split {
            (width * 0.5625).min((h - 200.) * 0.43).max(40.)
        } else {
            (h - 218.).max(38.)
        };
        let layout = if wide { ui.row() } else { ui.column() };
        layout.fill().gap(6).children(|ui| {
            let stage = ui.stack().w_fill().bg(Color::hex(0)).overflow_hidden();
            let (_, stage) = (if split && !wide {
                stage.h(height)
            } else {
                stage.h_fill()
            })
            .children_with_response(|ui| {
                // A decoded frame must never impose a minimum size on the surrounding controls.
                ui.column()
                    .absolute()
                    .left(0)
                    .top(0)
                    .fill()
                    .center()
                    .children(|ui| {
                        if let Some(frame) = frame {
                            let (x, y) = frame.size();
                            let ratio = x as f32 / y as f32;
                            let (vw, vh) = self.viewport;
                            let target = if vw > 0. && vh > 0. {
                                vw.min(vh * ratio)
                            } else {
                                width.min(height * ratio)
                            };
                            ui.stack()
                                .size(target, target / ratio)
                                .overflow_hidden()
                                .children(|ui| {
                                    ui.image(&frame).size(target, target / ratio);
                                    self.overlay(ui, ms);
                                });
                        } else {
                            ui.text("正在缓冲…").text_color(Color::hex(0xffffff));
                        }
                    });
            });
            let bounds = stage.rect();
            if bounds.w > 0. && bounds.h > 0. && self.viewport != (bounds.w, bounds.h) {
                self.viewport = (bounds.w, bounds.h);
                ui.request_repaint();
            }
            if split {
                let area = ui.column().gap(6).h_fill();
                (if wide { area.w(side) } else { area.w_fill() }).children(|ui| {
                    if *panel == 3 {
                        self.comments.show(ui, worker);
                    } else {
                        self.compose(ui, worker, ms, p.media_id);
                    }
                });
            }
        });
        if self.target.is_some() {
            ui.row().w_fill().items_center().gap(4).children(|ui| {
                if ui
                    .button(if self.hidden {
                        "弹幕关"
                    } else {
                        "弹幕开"
                    })
                    .ghost()
                    .clicked()
                {
                    self.hidden = !self.hidden;
                }
                if ui
                    .button(if *panel == 4 { "收起" } else { "发弹幕" })
                    .ghost()
                    .w_fill()
                    .clicked()
                {
                    *panel = if *panel == 4 { 0 } else { 4 };
                }
                if ui
                    .button(if *panel == 3 { "收起" } else { "评论" })
                    .icon(Icon::MessageCircle)
                    .ghost()
                    .clicked()
                {
                    *panel = if *panel == 3 { 0 } else { 3 };
                }
            });
        }
        Ok(())
    }
}
