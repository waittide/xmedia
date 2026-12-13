mod music;
mod video;
use super::{Item, Player, Task, Worker, client::Kind};
use axum::http::Method;
use cpui::{Color, IconName as Icon, Key, Ui};
use serde_json::json;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

#[derive(Default)]
pub struct Playback {
    pub player: Option<Player>,
    pub artwork: Option<(cpui::Bitmap, String)>,
    music: music::Loading,
    video: video::Video,
    pub expanded: bool,
    fullscreen: bool,
    panel: u8,
    pub queue: Vec<Item>,
    mode: u8,
    last_save: Option<Instant>,
    pub position: u64,
    pub duration: u64,
    last_line: Option<usize>,
    reported: bool,
    volume: Option<f64>,
    rate: Option<f64>,
}
fn icon(ui: &mut Ui<'_>, name: &str, icon: Icon) -> bool {
    ui.button(name)
        .icon(icon)
        .icon_only()
        .tooltip(name)
        .ghost()
        .clicked()
}
fn art(ui: &mut Ui<'_>, image: &cpui::Bitmap, size: f32) {
    let (w, h) = image.size();
    let factor = size / w.min(h) as f32;
    let (w, h) = (w as f32 * factor, h as f32 * factor);
    ui.stack()
        .size(size, size)
        .rounded(4)
        .overflow_hidden()
        .children(|ui| {
            ui.column()
                .absolute()
                .top((size - h) / 2.)
                .left((size - w) / 2.)
                .size(w, h)
                .children(|ui| {
                    ui.image(image).size(w, h);
                });
        });
}
fn clock(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
fn line_at(lines: &[(u64, String)], ms: u64) -> Option<usize> {
    if lines.last()?.0 == 0 {
        return None;
    }
    lines
        .partition_point(|(start, _)| *start <= ms)
        .checked_sub(1)
}
fn record(
    worker: &Worker,
    wake: &cpui::Waker,
    method: Method,
    path: String,
    data: serde_json::Value,
) {
    let _ = worker
        .commands
        .send((super::Command::Record(method, path, data), wake.clone()));
}
impl Playback {
    pub fn active(&self) -> bool {
        self.player.is_some()
    }
    pub fn start(&mut self, p: Player) {
        self.music = music::Loading::default();
        self.video = if p.video() {
            Self::video_for(&p)
        } else {
            Default::default()
        };
        self.expanded |= p.video();
        self.panel = 0;
        self.last_save = None;
        self.position = p.resume;
        self.duration = 0;
        self.last_line = None;
        self.reported = false;
        self.player = Some(p);
    }
    pub fn enqueue(&mut self, item: Item) {
        if !self.queue.iter().any(|i| i.id == item.id) {
            self.queue.push(item);
        }
    }
    pub fn prepare(&mut self, item: &Item, items: &[Item]) {
        if item.kind == Kind::Music && !self.queue.iter().any(|m| m.id == item.id) {
            self.queue = items
                .iter()
                .filter(|m| m.kind == Kind::Music)
                .cloned()
                .collect();
        }
        if item.kind == Kind::Video {
            self.queue = items
                .iter()
                .filter(|m| {
                    m.kind == Kind::Video
                        && (!item.group.is_empty() && m.group == item.group || m.id == item.id)
                })
                .cloned()
                .collect();
        }
    }
    fn neighbour(&self, delta: isize, auto: bool) -> Option<Item> {
        let id = self.player.as_ref()?.media_id?;
        let i = self.queue.iter().position(|m| m.id == id)?;
        let n = self.queue.len();
        let next = if auto && self.mode == 2 {
            i
        } else if self.mode == 3 && n > 1 {
            (i + 1 + Uuid::new_v4().as_u128() as usize % (n - 1)) % n
        } else {
            let next = i as isize + delta;
            if auto && self.mode == 0 && !(0..n as isize).contains(&next) {
                return None;
            }
            next.rem_euclid(n as isize) as usize
        };
        let mut item = self.queue[next].clone();
        if auto && next == i {
            item.position = 0;
        }
        Some(item)
    }
    pub fn save(&mut self, worker: &Worker, wake: &cpui::Waker, completed: bool) {
        let Some(p) = &self.player else { return };
        let Some(id) = p.media_id else { return };
        if !p.ready {
            return;
        }
        if p.video() {
            record(
                worker,
                wake,
                Method::PUT,
                format!("/video/videos/{id}/progress"),
                json!({"position_secs":self.position,"duration_secs":self.duration,"completed":completed,"selected_audio_stream":p.property("aid").parse::<u32>().ok(),"selected_subtitle":p.property("sid")}),
            );
        } else {
            let ids = self
                .queue
                .iter()
                .filter(|i| i.kind == Kind::Music)
                .map(|i| i.id)
                .collect::<Vec<_>>();
            record(
                worker,
                wake,
                Method::PUT,
                "/music/play-queue".into(),
                json!({"track_ids":ids,"current_track_id":id,"position_ms":if completed{0}else{self.position*1000}}),
            );
            if self.last_save.is_none()
                || !self.reported
                    && (completed
                        || self.position >= 240
                        || self.duration > 0 && self.position * 2 >= self.duration)
            {
                let submission = completed
                    || self.position >= 240
                    || self.duration > 0 && self.position * 2 >= self.duration;
                self.reported |= submission;
                let ms = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64;
                record(
                    worker,
                    wake,
                    Method::POST,
                    "/music/scrobble".into(),
                    json!({"track_id":id,"submission":submission,"played_at_ms":ms}),
                );
            }
        }
        self.last_save = Some(Instant::now());
    }
    fn exit_fullscreen(&mut self, ui: &mut Ui<'_>) {
        if self.fullscreen {
            ui.set_fullscreen(false);
            self.fullscreen = false;
        }
    }
    pub fn stop(&mut self, ui: &mut Ui<'_>) {
        self.exit_fullscreen(ui);
        self.expanded = false;
        self.music = music::Loading::default();
        self.video = Default::default();
        self.player = None;
        self.artwork = None;
    }
    pub fn show(
        &mut self,
        ui: &mut Ui<'_>,
        worker: &Worker,
        busy: bool,
    ) -> Result<Option<Task>, String> {
        let Some(p) = &mut self.player else {
            return Ok(None);
        };
        let was_ready = p.ready;
        if p.ended()? {
            self.save(worker, &ui.waker(), true);
            let next = self.neighbour(1, true);
            self.stop(ui);
            return Ok(next.map(Task::Open));
        }
        if p.ready && !was_ready {
            if let Some(v) = self.volume {
                p.set("volume", &v.to_string())?;
            }
            if let Some(rate) = self.rate {
                p.set("speed", &rate.to_string())?;
            }
        }
        ui.request_repaint_after(Duration::from_millis(if p.video() && !p.paused {
            16
        } else {
            200
        }));
        let now = p
            .property("time-pos")
            .parse::<f64>()
            .unwrap_or(self.position as f64);
        let ms = (now * 1000.) as u64;
        self.position = now as u64;
        self.duration = p.seconds("duration").max(self.duration);
        let action = super::session::take();
        if p.ready {
            p.paused = p.property("pause") == "yes";
        }
        let mut close = action == 6;
        let mut jump = match action {
            4 => -1,
            5 => 1,
            _ => 0,
        };
        let mut chosen = None;
        let mut save = false;
        let mut collapse = false;
        let width = ui.window_size().0;
        if self.expanded {
            ui.row().w_fill().items_center().gap(4).children(|ui| {
                collapse = icon(ui, "收起", Icon::ChevronDown);
                ui.text(&p.title).w_fill().font_semibold().truncate();
                if icon(ui, "队列", Icon::List) {
                    self.panel = if self.panel == 1 { 0 } else { 1 };
                }
                if icon(ui, "播放设置", Icon::Settings) {
                    self.panel = if self.panel == 2 { 0 } else { 2 };
                }
                if icon(ui, "全屏", Icon::Expand) {
                    self.fullscreen = !self.fullscreen;
                    ui.set_fullscreen(self.fullscreen);
                }
            });
            if super::back(ui) {
                if self.panel != 0 {
                    self.panel = 0;
                } else if self.fullscreen {
                    self.fullscreen = false;
                    ui.set_fullscreen(false);
                } else {
                    collapse = true;
                }
            }
            if self.panel == 1 {
                ui.select(
                    &mut self.mode,
                    &[
                        (0, "顺序播放"),
                        (1, "列表循环"),
                        (2, "单曲循环"),
                        (3, "随机播放"),
                    ],
                )
                .w_fill();
                let mut remove = None;
                let mut move_up = None;
                ui.scroll().fill().children(|ui| {
                    ui.column().gap(6).w_fill().children(|ui| {
                        for (i, item) in self.queue.iter().enumerate() {
                            let active = p.media_id == Some(item.id);
                            ui.row().w_fill().gap(4).items_center().children(|ui| {
                                let b = ui.button(&item.title).w_fill().disabled(busy);
                                if (if active { b.primary() } else { b.ghost() }).clicked() {
                                    chosen = Some(item.clone());
                                }
                                if i > 0 && icon(ui, "上移", Icon::ArrowUp) {
                                    move_up = Some(i);
                                }
                                if !active && icon(ui, "移出队列", Icon::Close) {
                                    remove = Some(i);
                                }
                            });
                        }
                        if self.queue.is_empty() {
                            ui.text("当前为独立媒体流").muted();
                        }
                    })
                });
                if let Some(i) = remove {
                    self.queue.remove(i);
                    save = true;
                }
                if let Some(i) = move_up {
                    self.queue.swap(i, i - 1);
                    save = true;
                }
            } else if self.panel == 2 {
                ui.scroll().fill().children(|ui| {
                    ui.column()
                        .w_fill()
                        .gap(12)
                        .children(|ui| -> Result<(), String> {
                            let mut volume = p.property("volume").parse::<f64>().unwrap_or(100.);
                            ui.text(format!("音量  {volume:.0}%"));
                            if ui
                                .slider(&mut volume, 0.0..=100.)
                                .step(1.)
                                .w_fill()
                                .changed()
                            {
                                p.set("volume", &volume.to_string())?;
                                self.volume = Some(volume);
                            }
                            let mut muted = p.property("mute") == "yes";
                            if super::style::switch(ui, "静音", &mut muted) {
                                p.set("mute", if muted { "yes" } else { "no" })?;
                            }
                            let mut rate = p.property("speed").parse::<f64>().unwrap_or(1.);
                            ui.text(format!("播放速度  {rate:.2}×"));
                            if ui
                                .slider(&mut rate, 0.25..=3.)
                                .step(0.05)
                                .w_fill()
                                .changed()
                            {
                                p.set("speed", &rate.to_string())?;
                                self.rate = Some(rate);
                            }
                            if p.video() {
                                for (label, key, kind) in
                                    [("音轨", "aid", "audio"), ("字幕", "sid", "sub")]
                                {
                                    ui.text(label);
                                    let mut id = p.property(key);
                                    let options = p.tracks(kind);
                                    if ui.select(&mut id, &options).w_fill().changed() {
                                        p.set(key, &id)?;
                                        save = true;
                                    }
                                }
                                if !cfg!(any(target_os = "android", target_os = "ios"))
                                    && ui.button("添加外挂字幕").clicked()
                                {
                                    ui.show_file_dialog(
                                        "subtitle",
                                        cpui::FileDialog::open_file()
                                            .filter("字幕", &["srt", "ass", "ssa", "vtt"]),
                                    );
                                }
                                if let Some(file) = ui
                                    .file_dialog_result("subtitle")
                                    .and_then(|paths| paths.first())
                                {
                                    p.add_subtitle(&file.to_string_lossy())?;
                                }
                                let mut delay =
                                    p.property("sub-delay").parse::<f64>().unwrap_or(0.);
                                ui.text(format!("字幕延迟 {delay:.1} 秒"));
                                if ui
                                    .slider(&mut delay, -10.0..=10.)
                                    .step(0.1)
                                    .w_fill()
                                    .changed()
                                {
                                    p.set("sub-delay", &delay.to_string())?;
                                }
                            }
                            Ok(())
                        })
                })?;
            } else if p.video() {
                self.video.show(ui, worker, p, ms, &mut self.panel)?;
            } else {
                let active = line_at(&p.lyrics, ms);
                let mut seek = None;
                let accent = ui.theme().accent;
                let height = ui.window_size().1;
                let wide = width >= 720. || width > height;
                let layout = if wide { ui.row() } else { ui.column() };
                layout.fill().gap(8).items_center().children(|ui| {
                    let header = ui.column().gap(6).items_center().justify_center();
                    let header = if wide {
                        header.w((width * 0.40).min(400.)).h_fill()
                    } else {
                        header.w_fill()
                    };
                    header
                        .py(if height > 530. { 10 } else { 0 })
                        .children(|ui| {
                            let size = if wide {
                                (width * 0.34).min((height - 254.).max(48.))
                            } else {
                                (width - 108.)
                                    .min(height * if p.lyrics.is_empty() { 0.37 } else { 0.25 })
                            }
                            .clamp(52., 330.);
                            if let Some((cover, _)) = &self.artwork {
                                art(ui, cover, size);
                            } else {
                                ui.column()
                                    .size(size, size)
                                    .rounded(6)
                                    .bg(accent.alpha(0.14))
                                    .center()
                                    .children(|ui| {
                                        ui.icon(Icon::Headphones).size(42).text_color(accent);
                                    });
                            }
                            ui.text(&p.title)
                                .font_semibold()
                                .text_size(if height > 530. { 23 } else { 16 })
                                .w_fill()
                                .text_align(cpui::Align::Center)
                                .truncate();
                            if !p.metadata.artist.is_empty() {
                                ui.text(&p.metadata.artist)
                                    .w_fill()
                                    .text_align(cpui::Align::Center)
                                    .muted()
                                    .truncate();
                            }
                        });
                    seek = self.music.show(ui, &p.lyrics, active, &mut self.last_line);
                });
                if let Some(at) = seek {
                    p.seek_to(at as f64 / 1000.)?;
                }
            }
            ui.row()
                .w_fill()
                .gap(8)
                .items_center()
                .children(|ui| -> Result<(), String> {
                    ui.text(clock(self.position)).text_sm();
                    let mut t = now;
                    if ui
                        .slider(&mut t, 0.0..=self.duration.max(1) as f64)
                        .w_fill()
                        .changed()
                        && self.duration > 0
                    {
                        p.seek_to(t)?;
                    }
                    ui.text(clock(self.duration)).text_sm();
                    Ok(())
                })?;
        }
        ui.row()
            .w_fill()
            .items_center()
            .justify_center()
            .gap(if width > 460. { 10 } else { 3 })
            .children(|ui| -> Result<(), String> {
                if !self.expanded {
                    let (_, hit) = ui
                        .row()
                        .w_fill()
                        .items_center()
                        .gap(10)
                        .children_with_response(|ui| {
                            if let Some((cover, _)) = &self.artwork {
                                art(ui, cover, 42.);
                            } else {
                                ui.icon(Icon::Expand).size(20);
                            }
                            ui.column().w_fill().gap(2).children(|ui| {
                                ui.text(&p.title).font_medium().w_fill().truncate();
                                if !p.metadata.artist.is_empty() {
                                    ui.text(&p.metadata.artist)
                                        .muted()
                                        .text_size(12)
                                        .w_fill()
                                        .truncate();
                                }
                            });
                        });
                    if hit.clicked() {
                        self.expanded = true;
                    }
                }
                if self.expanded && icon(ui, "上一首", Icon::SkipBack) {
                    jump = -1;
                }
                if self.expanded && ui.button("−10").ghost().clicked() {
                    p.seek(-10)?;
                }
                if ui
                    .button("播放或暂停")
                    .icon(if p.paused { Icon::Play } else { Icon::Pause })
                    .icon_only()
                    .tooltip("播放或暂停")
                    .primary()
                    .clicked()
                    || self.expanded && ui.take_key(Key::Space)
                {
                    p.toggle()?;
                    save = true;
                }
                if self.expanded && ui.button("+10").ghost().clicked() {
                    p.seek(10)?;
                }
                if icon(ui, "下一首", Icon::SkipForward) {
                    jump = 1;
                }
                close |= icon(ui, "停止", Icon::Close);
                Ok(())
            })?;
        if jump != 0 {
            chosen = self.neighbour(jump, false);
        }
        if save
            || close
            || chosen.is_some()
            || self
                .last_save
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(10))
        {
            self.save(worker, &ui.waker(), false);
        }
        if collapse {
            self.exit_fullscreen(ui);
            self.expanded = false;
        }
        if close {
            self.stop(ui);
        }
        Ok(chosen.map(Task::Open))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn active_lyric_follows_seek() {
        let lines = vec![(0, "a".into()), (1500, "b".into()), (1900, "c".into())];
        assert_eq!(line_at(&lines, 1499), Some(0));
        assert_eq!(line_at(&lines, 1900), Some(2));
        assert_eq!(line_at(&lines, 1500), Some(1));
        assert_eq!(line_at(&[], 4000), None);
    }
}
