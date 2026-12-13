use super::*;
use crate::native::{
    Pending,
    client::Kind,
    discussion::{Comments, Target},
};
use std::{collections::HashMap, sync::LazyLock};

// Match Web's FNV-1a over UTF-16 code units, including legacy numeric anchors.
fn fingerprint(s: &str) -> String {
    static SKIP: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"[\s\p{P}\p{S}]+").unwrap());
    let normalized = SKIP.replace_all(s, "").to_lowercase();
    let h = normalized
        .encode_utf16()
        .take(24)
        .fold(0x811c9dc5u32, |h, ch| {
            (h ^ u32::from(ch)).wrapping_mul(0x01000193)
        });
    format!("{h:08x}")
}
#[derive(Default)]
pub(super) struct BookComments {
    pub thread: Comments,
    pub badges: HashMap<usize, (String, u64)>,
    target: Option<Target>,
    hashes: Vec<(usize, String)>,
    pending: Option<Pending<Value>>,
    started: bool,
}
impl BookComments {
    pub fn new(item: &Item, ch: &Chapter, index: usize, page: &Page) -> Self {
        let id = match &ch.section {
            Section::Text(n) | Section::Tracked(n) => *n,
            Section::Html(_) => index as u64,
            _ => return Self::default(),
        };
        let target = Target::new(
            Kind::Book,
            Some(item.id),
            item.tracking.as_deref(),
            format!("ch:{id}"),
        );
        let mut hashes = vec![];
        let mut add = |i: usize, s: &str| {
            if !s.trim().is_empty() && !(i == 0 && s.trim() == ch.title.trim()) {
                hashes.push((i, fingerprint(s)));
            }
        };
        match page {
            Page::Text(s) => {
                for (i, line) in s.lines().enumerate() {
                    add(i, line);
                }
            }
            Page::Document(parts) => {
                for (i, part) in parts.iter().enumerate() {
                    if let Block::Text(s) | Block::Heading(s) | Block::Quote(s) = part {
                        add(i, s);
                    }
                }
            }
            _ => (),
        }
        Self {
            target,
            hashes,
            ..Self::default()
        }
    }
    fn resolve(&mut self, counts: &Value) {
        self.badges.clear();
        for (key, count) in counts.as_object().into_iter().flatten() {
            let count = count.as_u64().unwrap_or(0);
            if count == 0 {
                continue;
            }
            let (idx, hash) = key.split_once('|').unwrap_or((key, ""));
            let Ok(idx) = idx.parse::<usize>() else {
                continue;
            };
            let hit = if hash.is_empty() {
                None
            } else {
                self.hashes
                    .iter()
                    .enumerate()
                    .filter(|(_, (_, h))| h == hash)
                    .min_by_key(|(i, _)| i.abs_diff(idx))
                    .map(|(_, e)| e)
            };
            if let Some((i, _)) = hit.or_else(|| self.hashes.get(idx)) {
                let entry = self.badges.entry(*i).or_default();
                if entry.0.is_empty() || !hash.is_empty() {
                    entry.0.clone_from(key);
                }
                entry.1 += count;
            }
        }
    }
    pub fn poll(&mut self, ui: &Ui<'_>, worker: &Worker) {
        if (!self.started || std::mem::take(&mut self.thread.changed))
            && let Some(t) = self.target.clone()
        {
            self.started = true;
            self.pending = Some(worker.background(ui.waker(), move |client| async move {
                t.counts(&client).await
            }));
        }
        if let Some(res) = self.pending.as_ref().and_then(Pending::poll) {
            self.pending = None;
            if let Ok(v) = res {
                self.resolve(&v);
            }
        }
    }
}
impl Reader {
    pub(super) fn open_comments(&mut self, para: Option<(usize, String)>) {
        let Some(target) = self.comments.target.clone() else {
            return;
        };
        let (anchor, quote) = if let Some((block, s)) = para {
            let Some((idx, (_, hash))) = self
                .comments
                .hashes
                .iter()
                .enumerate()
                .find(|(_, p)| p.0 == block)
            else {
                return;
            };
            let key = self
                .comments
                .badges
                .get(&block)
                .map_or_else(|| format!("{idx}|{hash}"), |b| b.0.clone());
            (key, s)
        } else {
            (String::new(), self.chapters[self.index].title.clone())
        };
        self.comments.thread.open(target, anchor, quote);
        self.tools.timer = None;
        self.tools.visible = false;
        self.panel = Panel::Comments;
    }
}
#[test]
fn web_fingerprints_and_legacy_counts_follow_the_paragraph() {
    assert_eq!(fingerprint(" Hello，🌊！"), "4f9f2cab");
    let mut state = BookComments {
        hashes: vec![(1, fingerprint("甲")), (4, fingerprint("hello"))],
        ..Default::default()
    };
    state.resolve(&json!({"0":1,"0|4f9f2cab":3}));
    assert_eq!(state.badges[&1], ("0".into(), 1));
    assert_eq!(state.badges[&4], ("0|4f9f2cab".into(), 3));
}
