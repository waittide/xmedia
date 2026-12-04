use xmedia_core::domain::library::MediaKind;

use crate::domain::media::{
    BookMetaPatch, ComicMetaPatch, MediaFileDetail, MediaMetadataPatch, MediaMetadataPayload,
    MusicMetaPatch, VideoMetaPatch,
};
use crate::domain::scraper::{
    AggregateScrapeResponse, ScrapeQuery, ScrapeTargetKind, ScrapedMetadata,
};
#[cfg(test)]
pub(super) use xmedia_scraper::fallback_metadata_from_candidate;
pub(super) use xmedia_scraper::filter_scraped_metadata_by_groups;

pub(super) fn compute_scrape_confidence(query: &ScrapeQuery, agg: &AggregateScrapeResponse) -> u8 {
    if let Some(ref c) = agg.merged.confidence {
        return c.score;
    }
    xmedia_scraper::compute_match_confidence(
        query,
        &agg.merged.metadata,
        agg.details_by_provider.len(),
    )
    .score
}

fn has_lrc_timestamps(text: &str) -> bool {
    text.lines().any(|line| {
        let trimmed = line.trim_start();
        let Some(rest) = trimmed.strip_prefix('[') else {
            return false;
        };
        let Some((min_part, after_colon)) = rest.split_once(':') else {
            return false;
        };
        if min_part.is_empty()
            || min_part.len() > 4
            || !min_part.bytes().all(|b| b.is_ascii_digit())
        {
            return false;
        }
        let sec_bytes = after_colon.as_bytes();
        sec_bytes.len() >= 2 && sec_bytes[0].is_ascii_digit() && sec_bytes[1].is_ascii_digit()
    })
}

pub(super) fn existing_artwork_present(meta: &MediaMetadataPayload) -> bool {
    match meta {
        MediaMetadataPayload::Book(b) => b.has_cover,
        MediaMetadataPayload::Comic(c) => c.has_cover,
        MediaMetadataPayload::Music(m) => m.has_embedded_cover,
        MediaMetadataPayload::Video(v) => v.has_poster,
    }
}

pub(super) fn map_scraped_to_patch(
    media_kind: MediaKind,
    s: &ScrapedMetadata,
    write_sidecar_lrc: bool,
    existing_music_artist_non_empty: bool,
) -> MediaMetadataPatch {
    match media_kind {
        MediaKind::Book => MediaMetadataPatch::Book(BookMetaPatch {
            title: s.title.clone(),
            authors: (!s.creators.is_empty()).then(|| s.creators.clone()),
            series: s.series_or_album.clone(),
            subseries: None,
            series_index: s.track_or_episode_number.map(|n| n.to_string()),
            rating: s.rating.map(f64::from),
            description: s.summary.clone(),
            publisher: s.publisher_or_studio.clone(),
            published_at: s
                .published_date
                .clone()
                .or_else(|| s.year.map(|y| y.to_string())),
            language: s.language.clone(),
            isbn: s.isbn.clone(),
            tags: {
                let mut merged = s.genres.clone();
                for t in &s.tags {
                    if !merged.contains(t) {
                        merged.push(t.clone());
                    }
                }
                (!merged.is_empty()).then_some(merged)
            },
            locked_fields: None,
        }),
        MediaKind::Comic => {
            let is_chapter_scrape = s.track_or_episode_number.is_some();
            MediaMetadataPatch::Comic(ComicMetaPatch {
                series: s.series_or_album.clone().or_else(|| s.title.clone()),
                series_group: None,
                title: is_chapter_scrape.then(|| s.title.clone()).flatten(),
                number: s.track_or_episode_number.map(|n| n.to_string()),
                volume: is_chapter_scrape
                    .then(|| s.disc_or_season_number.map(f64::from))
                    .flatten(),
                summary: s.summary.clone(),
                writers: (!s.creators.is_empty()).then(|| s.creators.clone()),
                pencillers: (!s.illustrators_or_directors.is_empty())
                    .then(|| s.illustrators_or_directors.clone()),
                publisher: s.publisher_or_studio.clone(),
                genres: (!s.genres.is_empty()).then(|| s.genres.clone()),
                tags: (!s.tags.is_empty()).then(|| s.tags.clone()),
                year: s.year,
                language_iso: s.language.clone(),
                reading_direction: None,
            })
        }
        MediaKind::Music => {
            let best_lyrics = s.synced_lyrics.clone().or_else(|| s.plain_lyrics.clone());
            let sidecar_lrc = if write_sidecar_lrc {
                s.synced_lyrics
                    .as_deref()
                    .filter(|l| has_lrc_timestamps(l))
                    .map(str::to_string)
            } else {
                None
            };
            if s.target == Some(ScrapeTargetKind::Lyrics) {
                MediaMetadataPatch::Music(MusicMetaPatch {
                    embedded_lyrics: best_lyrics,
                    sidecar_lrc,
                    ..Default::default()
                })
            } else if s.target == Some(ScrapeTargetKind::MusicAlbum) {
                MediaMetadataPatch::Music(MusicMetaPatch {
                    title: None,
                    artist: if existing_music_artist_non_empty {
                        None
                    } else {
                        s.creators.first().cloned()
                    },
                    album_artist: (!s.creators.is_empty()).then(|| s.creators.join(", ")),
                    album: s.series_or_album.clone().or_else(|| s.title.clone()),
                    track_number: None,
                    disc_number: None,
                    year: s.year,
                    genre: s.genres.first().cloned(),
                    comment: None,
                    embedded_lyrics: None,
                    sidecar_lrc: None,
                })
            } else {
                MediaMetadataPatch::Music(MusicMetaPatch {
                    title: s.title.clone(),
                    artist: s.creators.first().cloned(),
                    album_artist: (!s.creators.is_empty()).then(|| s.creators.join(", ")),
                    album: s.series_or_album.clone(),
                    track_number: s.track_or_episode_number,
                    disc_number: s.disc_or_season_number,
                    year: s.year,
                    genre: s.genres.first().cloned(),
                    comment: None,
                    embedded_lyrics: best_lyrics,
                    sidecar_lrc,
                })
            }
        }
        MediaKind::Video => {
            let is_ep = s.target == Some(ScrapeTargetKind::TvShow)
                || s.track_or_episode_number.is_some()
                || s.series_or_album.is_some();
            MediaMetadataPatch::Video(VideoMetaPatch {
                is_episode: Some(is_ep),
                title: s.title.clone(),
                original_title: s.original_title.clone(),
                show_title: s.series_or_album.clone(),
                season_number: s.disc_or_season_number.and_then(|v| i32::try_from(v).ok()),
                episode_number: s.track_or_episode_number,
                year: s.year,
                rating: s.rating,
                summary: s.summary.clone(),
                genres: (!s.genres.is_empty()).then(|| s.genres.clone()),
                tags: (!s.tags.is_empty()).then(|| s.tags.clone()),
                actors: (!s.cast.is_empty()).then(|| s.cast.clone()),
                directors: (!s.illustrators_or_directors.is_empty())
                    .then(|| s.illustrators_or_directors.clone()),
                studio: s.publisher_or_studio.clone(),
                tmdb_id: s
                    .external_ids
                    .get("tmdb")
                    .cloned()
                    .or_else(|| (s.provider_id == "tmdb").then(|| s.external_id.clone())),
                bangumi_id: s
                    .external_ids
                    .get("bangumi")
                    .cloned()
                    .or_else(|| (s.provider_id == "bangumi").then(|| s.external_id.clone())),
                ..Default::default()
            })
        }
    }
}

fn strip_trailing_year_tag(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(idx) = trimmed.rfind(['(', '[']) {
        let suffix = trimmed[idx..].trim();
        if suffix.len() == 6
            && (suffix.ends_with(')') || suffix.ends_with(']'))
            && suffix[1..5]
                .parse::<i32>()
                .is_ok_and(|y| (1900..=2099).contains(&y))
        {
            return trimmed[..idx].trim().to_string();
        }
    }
    trimmed.to_string()
}

fn strip_comic_chapter_suffix(raw: &str) -> String {
    let cleaned = raw.replace('_', " ");
    let mut s = cleaned.trim();
    while s.starts_with('[') || s.starts_with('(') {
        let close = if s.starts_with('[') { ']' } else { ')' };
        if let Some(pos) = s.find(close) {
            s = s[pos + 1..].trim();
        } else {
            break;
        }
    }
    let lower = s.to_ascii_lowercase();
    for marker in [" vol.", " ch.", " chapter ", " 第"] {
        if let Some(pos) = lower.find(marker) {
            let head = s[..pos].trim();
            if !head.is_empty() {
                return head.to_string();
            }
        }
    }
    s.to_string()
}

pub(super) fn build_auto_query_from_detail(d: &MediaFileDetail) -> ScrapeQuery {
    match &d.metadata {
        MediaMetadataPayload::Music(m) => ScrapeQuery {
            target: Some(ScrapeTargetKind::MusicTrack),
            keyword: if m.title.trim().is_empty() {
                d.entry.display_title.clone()
            } else {
                m.title.trim().to_string()
            },
            artist_or_author: (!m.artist.trim().is_empty()).then(|| m.artist.trim().to_string()),
            album_or_series: (!m.album.trim().is_empty()).then(|| m.album.trim().to_string()),
            year: m.year,
            duration_secs: (m.duration_secs > 0).then_some(m.duration_secs),
            ..Default::default()
        },
        MediaMetadataPayload::Video(v) => {
            let raw_kw = if v.is_episode {
                v.show_title
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| {
                        if v.title.trim().is_empty() {
                            d.entry.display_title.as_str()
                        } else {
                            v.title.as_str()
                        }
                    })
            } else if v.title.trim().is_empty() {
                d.entry.display_title.as_str()
            } else {
                v.title.as_str()
            };
            ScrapeQuery {
                target: Some(if v.is_episode {
                    ScrapeTargetKind::TvShow
                } else {
                    ScrapeTargetKind::Movie
                }),
                keyword: strip_trailing_year_tag(raw_kw),
                year: v.year,
                season: v.season_number,
                episode: v.episode_number,
                duration_secs: (v.duration_secs > 0).then_some(v.duration_secs),
                ..Default::default()
            }
        }
        MediaMetadataPayload::Comic(c) => {
            let title_or_disp = c
                .title
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&d.entry.display_title);
            let keyword = c
                .series
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| strip_comic_chapter_suffix(title_or_disp));
            ScrapeQuery {
                target: Some(ScrapeTargetKind::Comic),
                keyword,
                artist_or_author: c.writers.first().cloned(),
                year: c.year,
                ..Default::default()
            }
        }
        MediaMetadataPayload::Book(b) => {
            let parsed_year = b
                .published_at
                .as_deref()
                .and_then(|s| s.get(0..4))
                .and_then(|y| y.parse::<i32>().ok());
            ScrapeQuery {
                target: Some(ScrapeTargetKind::Book),
                keyword: if b.title.trim().is_empty() {
                    d.entry.display_title.clone()
                } else {
                    b.title.trim().to_string()
                },
                artist_or_author: b.authors.first().cloned(),
                album_or_series: b.series.clone(),
                isbn: b.isbn.clone(),
                year: parsed_year,
                ..Default::default()
            }
        }
    }
}
