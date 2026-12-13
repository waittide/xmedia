//! A vertical comic chapter. Only the visible neighborhood retains decoded bitmaps.
use super::*;
use crate::native::{Pending, client::Kind, document, explore};
use cpui::Bitmap;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Strip {
    images: BTreeMap<u64, Bitmap>,
    ratios: BTreeMap<u64, f32>,
    pending: BTreeMap<u64, Pending<Bitmap>>,
    failed: BTreeSet<u64>,
    estimate: f32,
    total: u64,
    first: u64,
    last: u64,
    pub restore: Option<u64>,
    shift: f32,
}
impl Strip {
    fn ratio(&self, n: u64) -> f32 {
        self.ratios.get(&n).copied().unwrap_or(self.estimate)
    }
    fn before(&self, n: u64) -> f32 {
        self.estimate * n.saturating_sub(1) as f32
            + self
                .ratios
                .range(..n)
                .map(|(_, r)| r - self.estimate)
                .sum::<f32>()
    }
    fn page_at(&self, y: f32) -> u64 {
        let (mut lo, mut hi) = (1, self.total.max(1));
        while lo < hi {
            let mid = lo + (hi - lo).div_ceil(2);
            if self.before(mid) <= y {
                lo = mid
            } else {
                hi = mid - 1
            }
        }
        lo
    }
    pub fn draw(&self, ui: &mut Ui<'_>, width: f32) -> Option<u64> {
        let mut retry = None;
        let top = self.before(self.first) * width;
        if top > 0. {
            ui.column().w_fill().h(top).children(|_| {});
        }
        for n in self.first..=self.last {
            let h = width * self.ratio(n);
            if let Some(image) = self.images.get(&n) {
                ui.image(image).size(width, h).alt(format!("第 {n} 页"));
            } else {
                ui.column().w_fill().h(h).center().children(|ui| {
                    if self.failed.contains(&n) {
                        if ui.button(format!("重新加载第 {n} 页")).clicked() {
                            retry = Some(n);
                        }
                    } else {
                        ui.spinner();
                    }
                });
            }
        }
        let tail = (self.before(self.total + 1) - self.before(self.last + 1)) * width;
        if tail > 0. {
            ui.column().w_fill().h(tail).children(|_| {});
        }
        retry
    }
    pub fn offset(&mut self, width: f32, offset: f32) -> Option<f32> {
        let shift = std::mem::take(&mut self.shift);
        self.restore
            .take()
            .map(|n| self.before(n) * width)
            .or_else(|| (shift.abs() > 0.0001).then_some(offset + shift * width))
    }
    pub fn retry(&mut self, n: u64) {
        self.failed.remove(&n);
    }
}
fn aspect(image: &Bitmap) -> f32 {
    let (w, h) = image.size();
    h as f32 / w.max(1) as f32
}
impl Reader {
    pub(super) fn prepare_strip(&mut self, ui: &Ui<'_>, worker: &Worker) {
        let Section::Pages(chapter, total) = self.chapters[self.index].section else {
            return;
        };
        let Some(Page::Image(first)) = &self.page else {
            return;
        };
        let s = &mut self.strip;
        if s.total == 0 {
            s.total = total.max(1);
            s.estimate = aspect(first);
            s.images.insert(self.num, first.clone());
            s.restore = Some(self.num);
        }
        s.first = self.num.saturating_sub(2).max(1);
        s.last = (self.num + 3).min(s.total);
        s.images.retain(|n, _| *n >= s.first && *n <= s.last);
        s.pending.retain(|&n, pending| {
            let Some(result) = pending.poll() else {
                return true;
            };
            match result {
                Ok(image) => {
                    let ratio = aspect(&image);
                    if n < self.num {
                        s.shift += ratio - s.ratios.get(&n).copied().unwrap_or(s.estimate);
                    }
                    s.ratios.insert(n, ratio);
                    if n >= s.first && n <= s.last {
                        s.images.insert(n, image);
                    }
                }
                Err(_) => {
                    s.failed.insert(n);
                }
            }
            false
        });
        for n in (self.num..=s.last).chain((s.first..self.num).rev()) {
            if s.pending.len() >= 2 {
                break;
            }
            if s.images.contains_key(&n) || s.pending.contains_key(&n) || s.failed.contains(&n) {
                continue;
            }
            let url = self.preview.as_ref().map(|v| v.page_url(n));
            let path = match url {
                Some(Ok(url)) => url,
                Some(Err(_)) => {
                    s.failed.insert(n);
                    continue;
                }
                None => format!("/comic/chapters/{chapter}/pages/{n}"),
            };
            s.pending.insert(
                n,
                worker.background(ui.waker(), move |client| async move {
                    let bytes = client.get(&path).await?;
                    tokio::task::spawn_blocking(move || document::decode(bytes)).await?
                }),
            );
        }
    }
    pub(super) fn track_strip(&mut self, offset: f32, height: f32, width: f32, ui: &mut Ui<'_>) {
        let s = &self.strip;
        let next = if offset + height >= s.before(s.total + 1) * width - 1. {
            s.total
        } else {
            s.page_at((offset + height * 0.33) / width)
        };
        if next != self.num {
            self.num = next;
            self.dirty = Some(Instant::now());
            self.item.resume = Some((
                Some(match self.chapters[self.index].section {
                    Section::Pages(id, _) => id,
                    _ => return,
                }),
                next,
            ));
            ui.request_repaint();
        }
    }
}
impl super::online::Preview {
    fn page_url(&self, n: u64) -> anyhow::Result<String> {
        explore::proxy(
            &self.pages["pages"][n as usize - 1]["proxy_url"],
            Kind::Comic,
        )
    }
}
#[test]
fn progress_uses_measured_heights() {
    let mut s = Strip {
        total: 5,
        estimate: 1.5,
        ..Default::default()
    };
    s.ratios.insert(2, 3.);
    assert_eq!(s.page_at(2.), 2);
    assert_eq!(s.page_at(4.51), 3);
    assert_eq!(s.before(6), 9.);
}
