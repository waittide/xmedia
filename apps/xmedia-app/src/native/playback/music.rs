//! Each player owns its pending lookups. Switching tracks drops the old receivers.
use super::Playback;
use crate::native::{
    Pending, Worker,
    connections::{list, str_at},
};
use axum::http::Method;
use cpui::{Bitmap, Ui};
use serde_json::Value;

struct Cover {
    image: Bitmap,
    #[cfg(target_os = "android")]
    jpeg: Vec<u8>,
}
#[derive(Default)]
pub(super) struct Loading {
    started: bool,
    cover: Option<Pending<Cover>>,
    pub(super) lyrics: Option<Pending<Vec<(u64, String)>>>,
    pub(super) error: bool,
}
impl Loading {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui<'_>,
        lines: &[(u64, String)],
        active: Option<usize>,
        last_line: &mut Option<usize>,
    ) -> Option<u64> {
        let accent = ui.theme().accent;
        let timed = lines.last().is_some_and(|l| l.0 > 0);
        let mut focus = None;
        let mut seek = None;
        // CPUI scroll responses have no widget bounds. Measure the surrounding viewport.
        let ((_, area), viewport) = ui.column().fill().children_with_response(|ui| {
            ui.scroll().fill().children_with_response(|ui| {
                ui.column()
                    .w_fill()
                    .items_center()
                    .gap(6)
                    .px(12)
                    .py(8)
                    .children(|ui| {
                        if lines.is_empty() {
                            if self.lyrics.is_some() {
                                ui.text("正在加载歌词…").text_size(13).muted();
                            } else if self.error {
                                if ui.button("重新加载歌词").ghost().clicked() {
                                    self.retry();
                                }
                            } else {
                                ui.text("暂无歌词").text_size(13).muted();
                            }
                        }
                        for (i, (at, line)) in lines.iter().enumerate() {
                            let selected = timed && Some(i) == active;
                            let (_, response) = ui
                                .column()
                                .w_fill()
                                .min_h(44)
                                .justify_center()
                                .hover(|s| s.bg(accent.alpha(0.1)))
                                .children_with_response(|ui| {
                                    let text = ui
                                        .text(line)
                                        .w_fill()
                                        .text_align(cpui::Align::Center)
                                        .text_size(if selected { 21 } else { 18 });
                                    if selected {
                                        text.text_color(accent).font_bold();
                                    } else {
                                        text.muted();
                                    }
                                });
                            if timed && response.clicked() {
                                seek = Some(*at);
                            }
                            if selected && active != *last_line {
                                focus = Some(response.rect());
                            }
                        }
                    });
            })
        });
        if let Some(rect) = focus
            && rect.h > 0.
            && let Some(metrics) = ui.scroll_metrics(&area)
        {
            let center = rect.y - viewport.rect().y + (rect.h - metrics.viewport) / 2.;
            ui.set_scroll_offset(
                &area,
                (metrics.offset + center).clamp(0., metrics.max_offset()),
            );
            *last_line = active;
        } else if active.is_none() {
            *last_line = None;
        }

        seek
    }
    pub(super) fn retry(&mut self) {
        self.error = false;
        self.started = false;
    }
}
fn parse(data: &Value) -> Vec<(u64, String)> {
    let offset = data["offset_ms"].as_i64().unwrap_or_default();
    let mut lines: Vec<_> = list(data, "lines")
        .iter()
        .filter_map(|line| {
            let text = str_at(line, "text").trim();
            (!text.is_empty()).then(|| {
                (
                    line["start_ms"]
                        .as_u64()
                        .unwrap_or_default()
                        .saturating_add_signed(offset),
                    text.to_owned(),
                )
            })
        })
        .collect();
    if lines.is_empty() {
        lines.extend(
            str_at(data, "plain_text")
                .lines()
                .map(|s| (0, s.to_owned())),
        );
    } else {
        lines.sort_by_key(|v| v.0);
    }
    lines
}
impl Playback {
    pub(in crate::native) fn poll_metadata(&mut self, ui: &Ui<'_>, worker: &Worker) {
        let Some(player) = self.player.as_mut().filter(|p| !p.video()) else {
            return;
        };
        let state = &mut self.music;
        if !state.started {
            state.started = true;
            if let Some(path) = player.metadata.cover.clone() {
                state.cover = Some(worker.background(ui.waker(), move |client| async move {
                    let image = client.thumbnail(&path).await?;
                    #[cfg(target_os = "android")]
                    let jpeg = {
                        let (w, h) = image.size();
                        let mut bytes = Vec::new();
                        if let Some(rgba) = image::RgbaImage::from_raw(w, h, image.rgba().to_vec())
                        {
                            let art = image::DynamicImage::ImageRgba8(rgba)
                                .thumbnail(288, 288)
                                .into_rgb8();
                            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 84)
                                .encode_image(&art)?;
                        }
                        bytes
                    };
                    Ok(Cover {
                        image,
                        #[cfg(target_os = "android")]
                        jpeg,
                    })
                }));
            }
            let source = player.metadata.source.clone();
            let id = player.media_id;
            state.lyrics = Some(worker.background(ui.waker(), move |client| async move {
                if let Some(id) = id {
                    let result = client.json(&format!("/music/tracks/{id}/lyrics")).await;
                    if source.is_none() {
                        return result.map(|v| parse(&v));
                    }
                    if let Ok(data) = result {
                        let lines = parse(&data);
                        if !lines.is_empty() {
                            return Ok(lines);
                        }
                    }
                }
                let Some(payload) = source else {
                    return Ok(Vec::new());
                };
                let bytes = client
                    .request(Method::POST, "/music/online/lyrics", Some(payload))
                    .await?;
                Ok(parse(&serde_json::from_slice(&bytes)?))
            }));
        }
        if let Some(result) = state.cover.as_ref().and_then(Pending::poll) {
            state.cover = None;
            if let Ok(cover) = result {
                self.artwork = Some((cover.image, player.metadata.artist.clone()));
                #[cfg(target_os = "android")]
                {
                    player.metadata.thumbnail = cover.jpeg;
                }
            }
        }
        if let Some(result) = state.lyrics.as_ref().and_then(Pending::poll) {
            state.lyrics = None;
            match result {
                Ok(lines) => player.lyrics = lines,
                Err(_) => state.error = true,
            }
        }
    }
}
#[cfg(all(test, not(target_os = "android")))]
#[test]
fn current_lyric_stays_in_the_viewport_after_forward_and_backward_seeks() {
    #[derive(Default)]
    struct Panel {
        lyrics: Loading,
        active: usize,
        last: Option<usize>,
    }
    impl cpui::App for Panel {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let lines = (0..36)
                .map(|i| (i * 1000, format!("Test line {i}")))
                .collect::<Vec<_>>();
            ui.column().fill().children(|ui| {
                ui.column().w_fill().h(360).children(|_| {});
                self.lyrics
                    .show(ui, &lines, Some(self.active), &mut self.last);
            });
        }
    }
    let mut app = Panel::default();
    let mut ctx =
        cpui::Context::new(crate::native::theme(false).with_accent(cpui::Color::hex(0xff0000)));
    let mut out = cpui::Offscreen::new(390., 720., 1.).unwrap();
    for index in [0, 18, 35, 2, 11] {
        app.active = index;
        for _ in 0..4 {
            ctx.frame(&mut out, &mut app);
        }
        let pixels = &out.snapshot().pixels;
        let rows = pixels
            .chunks(390)
            .enumerate()
            .filter(|(_, p)| {
                p.iter()
                    .any(|c| (*c & 0xff0000) > 0xc00000 && (*c & 0xff00) < 0x5000)
            })
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        assert!(
            rows.len() >= 10,
            "lyric {index} is clipped, highlighted rows {rows:?}"
        );
        assert!(rows[0] >= 360);
    }
}
#[test]
fn both_lyrics_formats_are_supported() {
    use serde_json::json;
    assert_eq!(
        parse(
            &json!({"offset_ms":-120,"lines":[{"start_ms":940,"text":"乙"},{"start_ms":50,"text":"甲"}]})
        ),
        vec![(0, "甲".into()), (820, "乙".into())]
    );
    assert_eq!(parse(&json!({"plain_text":"甲\n乙"})).len(), 2);
}
