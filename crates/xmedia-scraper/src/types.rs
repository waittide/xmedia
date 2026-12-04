use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use xmedia_core::domain::library::MediaKind;

use crate::config::FieldGroupPriorities;

/// Granular scrape target kinds across the 4 media domains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScrapeTargetKind {
    Book,
    Comic,
    MusicTrack,
    MusicAlbum,
    Lyrics,
    Movie,
    TvShow,
}

impl ScrapeTargetKind {
    pub fn media_kind(self) -> MediaKind {
        match self {
            Self::Book => MediaKind::Book,
            Self::Comic => MediaKind::Comic,
            Self::MusicTrack | Self::MusicAlbum | Self::Lyrics => MediaKind::Music,
            Self::Movie | Self::TvShow => MediaKind::Video,
        }
    }
}

/// Self-describing metadata for a registered scraper provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderDescriptor {
    pub id: String,
    pub name: String,
    pub description: String,
    pub website: String,
    pub supported_targets: Vec<ScrapeTargetKind>,
    pub requires_api_key: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderStatusDto {
    #[serde(flatten)]
    pub descriptor: ProviderDescriptor,
    pub enabled: bool,
    pub credentials_ready: bool,
    pub configured: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScrapeCacheStatsDto {
    pub total_entries: usize,
    pub valid_entries: usize,
    pub total_bytes: u64,
}

/// Domain-neutral search query passed to any `ScraperProviderPort`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScrapeQuery {
    pub target: Option<ScrapeTargetKind>,
    /// Optional explicit provider IDs; when empty, all configured providers supporting `target` are queried.
    #[serde(default)]
    pub providers: Vec<String>,
    pub keyword: String,
    pub artist_or_author: Option<String>,
    pub album_or_series: Option<String>,
    pub year: Option<i32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub duration_secs: Option<u32>,
    pub isbn: Option<String>,
    pub locale: Option<String>,
}

/// Lightweight candidate item returned during search.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapeCandidate {
    pub provider_id: String,
    pub provider_name: String,
    pub external_id: String,
    pub target: ScrapeTargetKind,
    pub title: String,
    pub subtitle: Option<String>,
    pub year: Option<i32>,
    pub summary: Option<String>,
    pub cover_url: Option<String>,
    /// Pre-fetched lyrics if the provider returns lyrics directly on search (e.g. LRCLIB).
    pub synced_lyrics: Option<String>,
    pub plain_lyrics: Option<String>,
}

/// Rich normalized metadata fetched from a selected candidate.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ScrapedMetadata {
    pub provider_id: String,
    pub external_id: String,
    pub target: Option<ScrapeTargetKind>,
    pub title: Option<String>,
    pub original_title: Option<String>,
    pub series_or_album: Option<String>,
    pub creators: Vec<String>,
    pub illustrators_or_directors: Vec<String>,
    pub cast: Vec<String>,
    pub publisher_or_studio: Option<String>,
    pub year: Option<i32>,
    pub published_date: Option<String>,
    pub language: Option<String>,
    pub isbn: Option<String>,
    pub rating: Option<f32>,
    pub track_or_episode_number: Option<u32>,
    pub disc_or_season_number: Option<u32>,
    pub summary: Option<String>,
    #[serde(default)]
    pub show_summary: Option<String>,
    #[serde(default)]
    pub season_title: Option<String>,
    #[serde(default)]
    pub season_summary: Option<String>,
    #[serde(default)]
    pub season_poster_url: Option<String>,
    #[serde(default)]
    pub episode_still_url: Option<String>,
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    pub cover_url: Option<String>,
    pub backdrop_url: Option<String>,
    pub synced_lyrics: Option<String>,
    pub plain_lyrics: Option<String>,
    #[serde(default)]
    pub external_ids: BTreeMap<String, String>,
}

/// Identifies which scraper provider contributed a merged metadata field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldSourceBadge {
    pub provider_id: String,
    pub provider_name: String,
}

/// Candidate artwork asset collected across all compatible matched providers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtworkCandidate {
    /// `"cover"` | `"backdrop"` | `"season_poster"` | `"episode_still"`
    pub slot: String,
    pub url: String,
    pub provider_id: String,
    pub provider_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ConfidenceTier {
    High,
    Medium,
    #[default]
    Low,
}

impl ConfidenceTier {
    pub fn from_score(score: u8) -> Self {
        if score >= 82 {
            Self::High
        } else if score >= 55 {
            Self::Medium
        } else {
            Self::Low
        }
    }
}

/// Structured match confidence produced by the core weighted distance/similarity evaluator.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScrapeConfidence {
    pub score: u8,
    pub tier: ConfidenceTier,
    #[serde(default)]
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MergedScrapedResult {
    pub metadata: ScrapedMetadata,
    pub field_sources: BTreeMap<String, FieldSourceBadge>,
    #[serde(default)]
    pub artwork_candidates: Vec<ArtworkCandidate>,
    #[serde(default)]
    pub confidence: Option<ScrapeConfidence>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderBriefDto {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AggregateScrapeResponse {
    pub provider_order: Vec<ProviderBriefDto>,
    pub candidates: Vec<ScrapeCandidate>,
    pub selected_by_provider: BTreeMap<String, ScrapeCandidate>,
    pub details_by_provider: BTreeMap<String, ScrapedMetadata>,
    pub merged: MergedScrapedResult,
}

fn non_empty_str(opt: &Option<String>) -> Option<String> {
    opt.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn order_indices_for_group(
    ordered_sources: &[(FieldSourceBadge, ScrapedMetadata)],
    preferred_ids: Option<&[String]>,
) -> Vec<usize> {
    let mut indices: Vec<usize> = (0..ordered_sources.len()).collect();
    if let Some(prefs) = preferred_ids
        && !prefs.is_empty()
    {
        indices.sort_by_key(|&idx| {
            let pid = &ordered_sources[idx].0.provider_id;
            let pos = prefs.iter().position(|p| p == pid).unwrap_or(usize::MAX);
            (pos, idx)
        });
    }
    indices
}

/// Pure DDD Domain Service: merges `ScrapedMetadata` items ordered from highest to lowest priority.
pub fn merge_scraped_by_priority(
    ordered_sources: &[(FieldSourceBadge, ScrapedMetadata)],
    target: Option<ScrapeTargetKind>,
) -> MergedScrapedResult {
    merge_scraped_with_field_priorities(ordered_sources, target, None)
}

/// Universal-Scraper style waterfall merge with optional per-field-group priority overrides
/// (`"basic"`, `"summary"`, `"tags"`, `"lyrics"`, `"artwork"`) plus deduplicated artwork candidates.
pub fn merge_scraped_with_field_priorities(
    ordered_sources: &[(FieldSourceBadge, ScrapedMetadata)],
    target: Option<ScrapeTargetKind>,
    field_groups: Option<&FieldGroupPriorities>,
) -> MergedScrapedResult {
    let mut out = ScrapedMetadata {
        target,
        ..Default::default()
    };
    let mut sources: BTreeMap<String, FieldSourceBadge> = BTreeMap::new();

    let domain = target
        .or_else(|| ordered_sources.iter().find_map(|(_, m)| m.target))
        .map(ScrapeTargetKind::media_kind);
    let group_map = domain.and_then(|d| field_groups.map(|fg| fg.groups_for(d)));
    let group_order = |group: &str| -> Vec<usize> {
        let prefs = group_map.and_then(|m| m.get(group)).map(Vec::as_slice);
        order_indices_for_group(ordered_sources, prefs)
    };

    // Always preserve primary provider identity & union all external IDs in base priority order
    for (_, src) in ordered_sources {
        if out.provider_id.is_empty() && !src.provider_id.is_empty() {
            out.provider_id = src.provider_id.clone();
            out.external_id = src.external_id.clone();
        }
        if !src.provider_id.is_empty() && !src.external_id.is_empty() {
            out.external_ids
                .entry(src.provider_id.clone())
                .or_insert_with(|| src.external_id.clone());
        }
        for (k, v) in &src.external_ids {
            out.external_ids
                .entry(k.clone())
                .or_insert_with(|| v.clone());
        }
        if out.target.is_none() {
            out.target = src.target;
        }
    }

    // Group 1: basic bibliographic / core identity fields
    for idx in group_order("basic") {
        let (badge, src) = &ordered_sources[idx];
        if out.title.is_none()
            && let Some(v) = non_empty_str(&src.title)
        {
            out.title = Some(v);
            sources.insert("title".to_string(), badge.clone());
        }
        if out.original_title.is_none()
            && let Some(v) = non_empty_str(&src.original_title)
        {
            out.original_title = Some(v);
            sources.insert("original_title".to_string(), badge.clone());
        }
        if out.series_or_album.is_none()
            && let Some(v) = non_empty_str(&src.series_or_album)
        {
            out.series_or_album = Some(v);
            sources.insert("series_or_album".to_string(), badge.clone());
        }
        if out.creators.is_empty() && !src.creators.is_empty() {
            out.creators = src.creators.clone();
            sources.insert("creators".to_string(), badge.clone());
        }
        if out.illustrators_or_directors.is_empty() && !src.illustrators_or_directors.is_empty() {
            out.illustrators_or_directors = src.illustrators_or_directors.clone();
            sources.insert("illustrators_or_directors".to_string(), badge.clone());
        }
        if out.cast.is_empty() && !src.cast.is_empty() {
            out.cast = src.cast.clone();
            sources.insert("cast".to_string(), badge.clone());
        }
        if out.publisher_or_studio.is_none()
            && let Some(v) = non_empty_str(&src.publisher_or_studio)
        {
            out.publisher_or_studio = Some(v);
            sources.insert("publisher_or_studio".to_string(), badge.clone());
        }
        if out.year.is_none()
            && let Some(y) = src.year.filter(|&y| y > 0)
        {
            out.year = Some(y);
            sources.insert("year".to_string(), badge.clone());
        }
        if out.published_date.is_none()
            && let Some(v) = non_empty_str(&src.published_date)
        {
            out.published_date = Some(v);
            sources
                .entry("year".to_string())
                .or_insert_with(|| badge.clone());
        }
        if out.language.is_none()
            && let Some(v) = non_empty_str(&src.language)
        {
            out.language = Some(v);
            sources.insert("language".to_string(), badge.clone());
        }
        if out.isbn.is_none()
            && let Some(v) = non_empty_str(&src.isbn)
        {
            out.isbn = Some(v);
            sources.insert("isbn".to_string(), badge.clone());
        }
        if out.rating.is_none()
            && let Some(r) = src.rating.filter(|&r| r > 0.0)
        {
            out.rating = Some(r);
            sources.insert("rating".to_string(), badge.clone());
        }
        if out.track_or_episode_number.is_none()
            && let Some(n) = src.track_or_episode_number.filter(|&n| n > 0)
        {
            out.track_or_episode_number = Some(n);
            sources.insert("track_or_episode_number".to_string(), badge.clone());
        }
        let allow_zero_season = out.target == Some(ScrapeTargetKind::TvShow)
            || src.target == Some(ScrapeTargetKind::TvShow);
        if out.disc_or_season_number.is_none()
            && let Some(n) = src
                .disc_or_season_number
                .filter(|&n| n > 0 || allow_zero_season)
        {
            out.disc_or_season_number = Some(n);
            sources.insert("disc_or_season_number".to_string(), badge.clone());
        }
    }

    // Group 2: summaries / descriptions
    for idx in group_order("summary") {
        let (badge, src) = &ordered_sources[idx];
        if out.summary.is_none()
            && let Some(v) = non_empty_str(&src.summary)
        {
            out.summary = Some(v);
            sources.insert("summary".to_string(), badge.clone());
        }
        if out.show_summary.is_none()
            && let Some(v) = non_empty_str(&src.show_summary)
        {
            out.show_summary = Some(v);
            sources.insert("show_summary".to_string(), badge.clone());
        }
        if out.season_title.is_none()
            && let Some(v) = non_empty_str(&src.season_title)
        {
            out.season_title = Some(v);
            sources.insert("season_title".to_string(), badge.clone());
        }
        if out.season_summary.is_none()
            && let Some(v) = non_empty_str(&src.season_summary)
        {
            out.season_summary = Some(v);
            sources.insert("season_summary".to_string(), badge.clone());
        }
    }

    // Group 3: genres & tags
    for idx in group_order("tags") {
        let (badge, src) = &ordered_sources[idx];
        if out.genres.is_empty() && !src.genres.is_empty() {
            out.genres = src.genres.clone();
            sources.insert("genres".to_string(), badge.clone());
        }
        if out.tags.is_empty() && !src.tags.is_empty() {
            out.tags = src.tags.clone();
            sources.insert("tags".to_string(), badge.clone());
        }
    }

    // Group 4: artwork + candidate pool across all compatible providers
    let mut artwork_candidates: Vec<ArtworkCandidate> = Vec::new();
    let mut seen_art: HashSet<(String, String)> = HashSet::new();
    for idx in group_order("artwork") {
        let (badge, src) = &ordered_sources[idx];
        let mut push_art = |slot: &str, url: &str| {
            let key = (slot.to_string(), url.to_string());
            if seen_art.insert(key) {
                artwork_candidates.push(ArtworkCandidate {
                    slot: slot.to_string(),
                    url: url.to_string(),
                    provider_id: badge.provider_id.clone(),
                    provider_name: badge.provider_name.clone(),
                });
            }
        };

        if let Some(v) = non_empty_str(&src.cover_url) {
            push_art("cover", &v);
            if out.cover_url.is_none() {
                out.cover_url = Some(v);
                sources.insert("cover_url".to_string(), badge.clone());
            }
        }
        if let Some(v) = non_empty_str(&src.backdrop_url) {
            push_art("backdrop", &v);
            if out.backdrop_url.is_none() {
                out.backdrop_url = Some(v);
                sources.insert("backdrop_url".to_string(), badge.clone());
            }
        }
        if let Some(v) = non_empty_str(&src.season_poster_url) {
            push_art("season_poster", &v);
            if out.season_poster_url.is_none() {
                out.season_poster_url = Some(v);
                sources.insert("season_poster_url".to_string(), badge.clone());
            }
        }
        if let Some(v) = non_empty_str(&src.episode_still_url) {
            push_art("episode_still", &v);
            if out.episode_still_url.is_none() {
                out.episode_still_url = Some(v);
                sources.insert("episode_still_url".to_string(), badge.clone());
            }
        }
    }

    // Group 5: lyrics
    for idx in group_order("lyrics") {
        let (badge, src) = &ordered_sources[idx];
        if out.synced_lyrics.is_none()
            && let Some(v) = non_empty_str(&src.synced_lyrics)
        {
            out.synced_lyrics = Some(v);
            sources.insert("lyrics".to_string(), badge.clone());
        }
        if out.plain_lyrics.is_none()
            && let Some(v) = non_empty_str(&src.plain_lyrics)
        {
            out.plain_lyrics = Some(v);
            if out.synced_lyrics.is_none() {
                sources
                    .entry("lyrics".to_string())
                    .or_insert_with(|| badge.clone());
            }
        }
    }

    MergedScrapedResult {
        metadata: out,
        field_sources: sources,
        artwork_candidates,
        confidence: None,
    }
}

pub fn normalize_title_for_match(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub fn normalize_isbn(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_digit() || *c == 'X' || *c == 'x')
        .flat_map(char::to_uppercase)
        .collect()
}

/// Normalized character similarity in `[0.0, 1.0]` using bounded Levenshtein distance.
fn normalized_edit_similarity(a: &str, b: &str) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    let ac: Vec<char> = a.chars().take(96).collect();
    let bc: Vec<char> = b.chars().take(96).collect();
    let n = ac.len();
    let m = bc.len();
    let max_len = n.max(m);
    if max_len == 0 {
        return 0.0;
    }
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut curr = vec![0usize; m + 1];
    for (i, &ca) in ac.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in bc.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    1.0 - (prev[m] as f64 / max_len as f64)
}

/// Computes a weighted, beets-inspired match confidence score (`0..=100`) and confidence tier.
pub fn compute_match_confidence(
    query: &ScrapeQuery,
    meta: &ScrapedMetadata,
    compatible_source_count: usize,
) -> ScrapeConfidence {
    let has_title = meta.title.as_deref().is_some_and(|s| !s.trim().is_empty());
    let has_any_useful = has_title
        || meta.cover_url.is_some()
        || meta.summary.is_some()
        || meta.synced_lyrics.is_some()
        || meta.plain_lyrics.is_some();
    if !has_any_useful {
        return ScrapeConfidence {
            score: 0,
            tier: ConfidenceTier::Low,
            reasons: vec!["no_metadata".into()],
        };
    }

    let mut reasons: Vec<String> = Vec::new();
    let mut score: f64 = if has_title { 30.0 } else { 20.0 };

    // 1. Exact ISBN match (strongest possible book identifier)
    let mut isbn_exact = false;
    if let (Some(qi), Some(mi)) = (query.isbn.as_deref(), meta.isbn.as_deref()) {
        let qn = normalize_isbn(qi);
        let mn = normalize_isbn(mi);
        if !qn.is_empty() && !mn.is_empty() {
            if qn == mn {
                score += 55.0;
                isbn_exact = true;
                reasons.push("isbn_exact".into());
            } else {
                score -= 20.0;
                reasons.push("isbn_mismatch".into());
            }
        }
    }

    // 2. Title similarity against title / original_title / series_or_album
    let kw_norm = normalize_title_for_match(&query.keyword);
    if !kw_norm.is_empty() {
        let candidates: Vec<String> = [&meta.title, &meta.original_title, &meta.series_or_album]
            .into_iter()
            .flatten()
            .map(|s| normalize_title_for_match(s))
            .filter(|s| !s.is_empty())
            .collect();
        if let Some(best_sim) = candidates
            .iter()
            .map(|c| {
                if c == &kw_norm {
                    1.0
                } else if c.len() >= 2
                    && kw_norm.len() >= 2
                    && (c.contains(&kw_norm) || kw_norm.contains(c))
                {
                    normalized_edit_similarity(&kw_norm, c).max(0.78)
                } else {
                    normalized_edit_similarity(&kw_norm, c)
                }
            })
            .reduce(f64::max)
        {
            if best_sim >= 0.999 {
                score += 48.0;
                reasons.push("title_exact".into());
            } else if best_sim >= 0.78 {
                score += 36.0 * best_sim;
                reasons.push("title_close".into());
            } else if best_sim >= 0.45 {
                score += 22.0 * best_sim;
                reasons.push("title_partial".into());
            } else if !isbn_exact {
                // Weak title match without strong identifier
                score -= 10.0;
                reasons.push("title_weak".into());
            }
        }
    }

    // 3. Creator / artist / author match
    if let Some(qa) = query
        .artist_or_author
        .as_deref()
        .map(normalize_title_for_match)
        && !qa.is_empty()
        && !meta.creators.is_empty()
    {
        let best_creator = meta
            .creators
            .iter()
            .chain(meta.illustrators_or_directors.iter())
            .map(|c| normalize_title_for_match(c))
            .filter(|c| !c.is_empty())
            .map(|c| {
                if c == qa
                    || (c.len() >= 2 && qa.len() >= 2 && (c.contains(&qa) || qa.contains(&c)))
                {
                    1.0
                } else {
                    normalized_edit_similarity(&qa, &c)
                }
            })
            .reduce(f64::max)
            .unwrap_or(0.0);
        if best_creator >= 0.8 {
            score += 14.0;
            reasons.push("creator_match".into());
        } else if best_creator < 0.25 && qa.is_ascii() == meta.creators[0].is_ascii() {
            score -= 8.0;
            reasons.push("creator_mismatch".into());
        }
    }

    // 4. Year closeness (with penalty for large divergence)
    if let (Some(qy), Some(my)) = (query.year, meta.year) {
        let diff = (qy - my).abs();
        if diff == 0 {
            score += 10.0;
            reasons.push("year_exact".into());
        } else if diff == 1 {
            score += 6.0;
            reasons.push("year_near".into());
        } else if diff > 3 && !isbn_exact {
            score -= 12.0;
            reasons.push("year_mismatch".into());
        }
    }

    // 5. Multi-source corroboration
    if compatible_source_count >= 2 {
        score += 8.0;
        reasons.push("multi_source_corroborated".into());
    }

    let clamped = score.round().clamp(0.0, 100.0) as u8;
    ScrapeConfidence {
        score: clamped,
        tier: ConfidenceTier::from_score(clamped),
        reasons,
    }
}

/// Checks whether a lower-priority provider's metadata refers to the same work as the primary
/// result, blocking unrelated secondary enrichment during automatic `aggregate` waterfall merge.
pub fn is_compatible_secondary_source(
    primary: &ScrapedMetadata,
    secondary: &ScrapedMetadata,
    target: Option<ScrapeTargetKind>,
) -> bool {
    // Shortcut: if both sources declare the same canonical cross-source external ID (e.g. imdb/tmdb/isbn/mal)
    for (k, v1) in &primary.external_ids {
        if let Some(v2) = secondary.external_ids.get(k) {
            let a = v1.trim();
            let b = v2.trim();
            if !a.is_empty() && !b.is_empty() {
                if a.eq_ignore_ascii_case(b) {
                    return true;
                }
                if matches!(
                    k.as_str(),
                    "imdb" | "tmdb" | "isbn" | "bangumi" | "anilist" | "musicbrainz"
                ) {
                    return false;
                }
            }
        }
    }

    if let (Some(i1), Some(i2)) = (primary.isbn.as_deref(), secondary.isbn.as_deref()) {
        let n1 = normalize_isbn(i1);
        let n2 = normalize_isbn(i2);
        if !n1.is_empty() && !n2.is_empty() && n1 != n2 {
            return false;
        }
    }

    let eff_target = target.or(primary.target).or(secondary.target);

    if matches!(
        eff_target,
        Some(
            ScrapeTargetKind::Movie
                | ScrapeTargetKind::TvShow
                | ScrapeTargetKind::MusicTrack
                | ScrapeTargetKind::MusicAlbum
        )
    ) && let (Some(y1), Some(y2)) = (primary.year, secondary.year)
        && (y1 - y2).abs() > 2
    {
        return false;
    }

    if matches!(
        eff_target,
        Some(
            ScrapeTargetKind::MusicTrack | ScrapeTargetKind::MusicAlbum | ScrapeTargetKind::Lyrics
        )
    ) {
        let p_title_low = primary.title.as_deref().unwrap_or("").to_lowercase();
        let s_title_low = secondary.title.as_deref().unwrap_or("").to_lowercase();
        for cover_marker in ["翻唱", "原唱", "伴奏", "ktv", "karaoke", "铃声"] {
            if s_title_low.contains(cover_marker) && !p_title_low.contains(cover_marker) {
                return false;
            }
        }
    }

    let collect_titles = |m: &ScrapedMetadata| -> Vec<String> {
        [&m.title, &m.original_title, &m.series_or_album]
            .into_iter()
            .flatten()
            .map(|s| normalize_title_for_match(s))
            .filter(|s| !s.is_empty())
            .collect()
    };
    let p_titles = collect_titles(primary);
    let s_titles = collect_titles(secondary);
    if !p_titles.is_empty() && !s_titles.is_empty() {
        let has_title_overlap = p_titles.iter().any(|pt| {
            s_titles.iter().any(|st| {
                pt == st
                    || (pt.chars().count() >= 2
                        && st.chars().count() >= 2
                        && (pt.contains(st) || st.contains(pt)))
            })
        });
        if !has_title_overlap {
            let is_cn_webnovel = |id: &str| crate::config::is_webnovel_serial_only_provider(id);
            if is_cn_webnovel(&primary.provider_id) || is_cn_webnovel(&secondary.provider_id) {
                return false;
            }
            let p_ascii = p_titles.iter().all(|t| t.is_ascii());
            let s_ascii = s_titles.iter().all(|t| t.is_ascii());
            if p_ascii && s_ascii {
                let p_creators: Vec<String> = primary
                    .creators
                    .iter()
                    .map(|c| normalize_title_for_match(c))
                    .filter(|c| !c.is_empty())
                    .collect();
                let s_creators: Vec<String> = secondary
                    .creators
                    .iter()
                    .map(|c| normalize_title_for_match(c))
                    .filter(|c| !c.is_empty())
                    .collect();
                let creator_match = p_creators.iter().any(|pc| {
                    s_creators.iter().any(|sc| {
                        pc == sc
                            || (pc.len() >= 2
                                && sc.len() >= 2
                                && (pc.contains(sc) || sc.contains(pc)))
                    })
                });
                if !creator_match {
                    return false;
                }
            }
        }
    }

    if matches!(
        eff_target,
        Some(
            ScrapeTargetKind::Book
                | ScrapeTargetKind::Comic
                | ScrapeTargetKind::MusicTrack
                | ScrapeTargetKind::MusicAlbum
                | ScrapeTargetKind::Lyrics
        )
    ) && !primary.creators.is_empty()
        && !secondary.creators.is_empty()
    {
        let p_creators: Vec<String> = primary
            .creators
            .iter()
            .map(|c| normalize_title_for_match(c))
            .filter(|c| !c.is_empty())
            .collect();
        let s_creators: Vec<String> = secondary
            .creators
            .iter()
            .map(|c| normalize_title_for_match(c))
            .filter(|c| !c.is_empty())
            .collect();
        let p_ascii = p_creators.iter().all(|c| c.is_ascii());
        let s_ascii = s_creators.iter().all(|c| c.is_ascii());
        let involves_cn_webnovel =
            crate::config::is_webnovel_serial_only_provider(&primary.provider_id)
                || crate::config::is_webnovel_serial_only_provider(&secondary.provider_id);
        if !p_creators.is_empty()
            && !s_creators.is_empty()
            && (p_ascii == s_ascii || involves_cn_webnovel)
        {
            let same_author = p_creators.iter().any(|pc| {
                s_creators
                    .iter()
                    .any(|sc| pc == sc || pc.contains(sc) || sc.contains(pc))
            });
            if !same_author {
                return false;
            }
        }
    }

    true
}

/// Scores how closely a candidate's primary/original title and year match the user's search query.
pub fn score_candidate_relevance(
    keyword: &str,
    year_hint: Option<i32>,
    primary_title: &str,
    alt_title: Option<&str>,
    cand_year: Option<i32>,
    popularity_votes: u32,
) -> i32 {
    let kw_trim = keyword.trim().to_lowercase();
    let kw_norm = normalize_title_for_match(keyword);
    if kw_norm.is_empty() {
        return 0;
    }

    let pri_trim = primary_title.trim().to_lowercase();
    let pri_norm = normalize_title_for_match(primary_title);
    let alt_trim = alt_title
        .map(|s| s.trim().to_lowercase())
        .unwrap_or_default();
    let alt_norm = alt_title.map(normalize_title_for_match).unwrap_or_default();

    let mut score = 0i32;

    if pri_trim == kw_trim || (!alt_trim.is_empty() && alt_trim == kw_trim) {
        score += 1200;
    } else if pri_norm == kw_norm || (!alt_norm.is_empty() && alt_norm == kw_norm) {
        score += 950;
    } else if pri_norm.starts_with(&kw_norm)
        || (!alt_norm.is_empty() && alt_norm.starts_with(&kw_norm))
    {
        let extra_chars = pri_norm
            .chars()
            .count()
            .saturating_sub(kw_norm.chars().count()) as i32;
        score += (420 - extra_chars * 18).max(80);
    } else if pri_norm.contains(&kw_norm) || (!alt_norm.is_empty() && alt_norm.contains(&kw_norm)) {
        score += 120;
    }

    let spinoff_markers = [
        "～",
        "~",
        "ミニ",
        "小剧场",
        "总集篇",
        "ova",
        "oad",
        "特典",
        "sp",
    ];
    for marker in spinoff_markers {
        if (pri_trim.contains(marker) || alt_trim.contains(marker)) && !kw_trim.contains(marker) {
            score -= 260;
            break;
        }
    }

    if let (Some(want_y), Some(got_y)) = (year_hint, cand_year) {
        if want_y == got_y {
            score += 280;
        } else if (want_y - got_y).abs() == 1 {
            score += 90;
        }
    }

    score += (popularity_votes.min(15_000) / 50) as i32;
    score
}

/// Promotes the highest-priority provider that achieved an exact normalized title (and optional
/// author) match to index `0` when the top-priority provider only returned a fuzzy/derivative hit.
pub fn promote_exact_match_anchor(
    sources: &mut Vec<(FieldSourceBadge, ScrapedMetadata)>,
    query: &ScrapeQuery,
) {
    if sources.len() <= 1 {
        return;
    }
    if query.isbn.as_deref().is_some_and(|s| !s.trim().is_empty()) {
        return;
    }
    let kw_norm = normalize_title_for_match(&query.keyword);
    if kw_norm.is_empty() {
        return;
    }
    let author_norm = query
        .artist_or_author
        .as_deref()
        .map(normalize_title_for_match)
        .unwrap_or_default();

    let exact_title = |m: &ScrapedMetadata| -> bool {
        [&m.title, &m.original_title, &m.series_or_album]
            .into_iter()
            .flatten()
            .any(|t| normalize_title_for_match(t) == kw_norm)
    };
    let prefix_title = |m: &ScrapedMetadata| -> bool {
        [&m.title, &m.original_title, &m.series_or_album]
            .into_iter()
            .flatten()
            .any(|t| {
                let nt = normalize_title_for_match(t);
                nt == kw_norm
                    || (kw_norm.chars().count() >= 3
                        && (nt.contains(&kw_norm)
                            || (nt.chars().count() >= 3 && kw_norm.contains(&nt))))
            })
    };
    let match_author = |m: &ScrapedMetadata| -> bool {
        !author_norm.is_empty()
            && m.creators
                .iter()
                .chain(m.illustrators_or_directors.iter())
                .any(|c| {
                    let nc = normalize_title_for_match(c);
                    nc == author_norm
                        || (author_norm.chars().count() >= 2 && nc.contains(&author_norm))
                })
    };

    if !author_norm.is_empty() {
        if exact_title(&sources[0].1) && match_author(&sources[0].1) {
            return;
        }
        if let Some(idx) = sources
            .iter()
            .position(|(_, m)| exact_title(m) && match_author(m))
        {
            if idx > 0 {
                let item = sources.remove(idx);
                sources.insert(0, item);
            }
            return;
        }
        if !(prefix_title(&sources[0].1) && match_author(&sources[0].1))
            && let Some(idx) = sources
                .iter()
                .position(|(_, m)| prefix_title(m) && match_author(m))
        {
            if idx > 0 {
                let item = sources.remove(idx);
                sources.insert(0, item);
            }
            return;
        }
    }

    if exact_title(&sources[0].1) {
        return;
    }
    if let Some(idx) = sources.iter().position(|(_, m)| exact_title(m))
        && idx > 0
    {
        let item = sources.remove(idx);
        sources.insert(0, item);
    }
}

/// Filters a `ScrapedMetadata` down to only the requested field groups (`"basic"`, `"summary"`,
/// `"tags"`, `"lyrics"`). Empty slice preserves all groups.
pub fn filter_scraped_metadata_by_groups(
    mut meta: ScrapedMetadata,
    groups: &[String],
) -> ScrapedMetadata {
    if groups.is_empty() {
        return meta;
    }
    let has = |g: &str| groups.iter().any(|item| item.eq_ignore_ascii_case(g));
    if !has("basic") {
        meta.title = None;
        meta.original_title = None;
        meta.series_or_album = None;
        meta.creators.clear();
        meta.illustrators_or_directors.clear();
        meta.cast.clear();
        meta.publisher_or_studio = None;
        meta.year = None;
        meta.published_date = None;
        meta.language = None;
        meta.isbn = None;
        meta.rating = None;
        meta.track_or_episode_number = None;
        meta.disc_or_season_number = None;
    }
    if !has("summary") {
        meta.summary = None;
        meta.show_summary = None;
        meta.season_title = None;
        meta.season_summary = None;
    }
    if !has("tags") {
        meta.genres.clear();
        meta.tags.clear();
    }
    if !has("lyrics") {
        meta.synced_lyrics = None;
        meta.plain_lyrics = None;
    }
    meta
}

/// Converts a lightweight search candidate into fallback `ScrapedMetadata` when `fetch_detail` fails.
pub fn fallback_metadata_from_candidate(cand: &ScrapeCandidate) -> ScrapedMetadata {
    let mut creators: Vec<String> = Vec::new();
    let mut genres: Vec<String> = Vec::new();
    let mut series_or_album: Option<String> = None;
    let mut publisher_or_studio: Option<String> = None;
    let mut language: Option<String> = None;

    const CN_NOVEL_PROVIDERS: &[&str] = &[
        "qidian", "fanqie", "qimao", "17k", "ciweimao", "sfacg", "faloo", "jjwxc",
    ];
    const MUSIC_PROVIDERS: &[&str] = &[
        "qq",
        "netease",
        "kugou",
        "kuwo",
        "migu",
        "taihe",
        "qishui",
        "musicbrainz",
        "itunes",
        "lrclib",
    ];

    if let Some(sub) = cand
        .subtitle
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let parts: Vec<&str> = sub
            .split(" · ")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if CN_NOVEL_PROVIDERS.contains(&cand.provider_id.as_str()) {
            if let Some(first) = parts.first() {
                creators.push((*first).to_string());
            }
            if let Some(second) = parts.get(1) {
                genres.push((*second).to_string());
            }
        } else if MUSIC_PROVIDERS.contains(&cand.provider_id.as_str()) {
            if let Some(first) = parts.first() {
                for artist in first
                    .split(['/', '、'])
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    if !creators.iter().any(|c| c == artist) {
                        creators.push(artist.to_string());
                    }
                }
            }
            if let Some(second) = parts.get(1) {
                series_or_album = Some((*second).to_string());
            }
        } else if matches!(
            cand.target,
            ScrapeTargetKind::Book | ScrapeTargetKind::Comic
        ) {
            if let Some(first) = parts.first() {
                for author in first.split(" / ").map(str::trim).filter(|s| !s.is_empty()) {
                    if !creators.iter().any(|c| c == author) {
                        creators.push(author.to_string());
                    }
                }
            }
            if let Some(second) = parts.get(1) {
                publisher_or_studio = Some((*second).to_string());
            }
        }
    }

    if CN_NOVEL_PROVIDERS.contains(&cand.provider_id.as_str()) {
        if publisher_or_studio.is_none() && !cand.provider_name.trim().is_empty() {
            publisher_or_studio = Some(cand.provider_name.clone());
        }
        language = Some("zh-CN".to_string());
    }

    let mut external_ids = BTreeMap::new();
    if !cand.provider_id.trim().is_empty() && !cand.external_id.trim().is_empty() {
        external_ids.insert(cand.provider_id.clone(), cand.external_id.clone());
    }

    ScrapedMetadata {
        provider_id: cand.provider_id.clone(),
        external_id: cand.external_id.clone(),
        target: Some(cand.target),
        title: Some(cand.title.clone()),
        series_or_album,
        creators,
        publisher_or_studio,
        year: cand.year,
        language,
        summary: cand.summary.clone(),
        genres,
        cover_url: cand.cover_url.clone(),
        synced_lyrics: cand.synced_lyrics.clone(),
        plain_lyrics: cand.plain_lyrics.clone(),
        external_ids,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests;
