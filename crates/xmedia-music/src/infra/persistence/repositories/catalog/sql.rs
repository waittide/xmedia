use std::collections::HashSet;

use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::LibraryId;
pub(super) use xmedia_core::infra::persistence::sql::{
    SqlBuilder, SqlDialect, SqlValue, row_fields, val_bool, val_i64, val_opt_i64, val_opt_string,
    val_string, val_timestamp, val_uuid,
};

use crate::domain::catalog::{
    Album, AlbumId, Artist, ArtistId, AudioFormat, ReplayGain, SortOrder, Track, TrackId,
    TrackQuery, TrackSortField, TrackSource,
};

pub(super) const TRACK_SELECT_COLUMNS: &str = "t.id, t.library_id, t.album_id, t.artist_id, \
    t.album_artist_id, t.title, t.artist_name, t.album_artist_name, t.album_title, \
    t.track_number, t.disc_number, t.year, t.genre, t.duration_secs, t.bit_rate_kbps, \
    t.sample_rate_hz, t.bit_depth, t.channels, t.format, t.file_size, t.file_hash, \
    t.replay_gain, t.has_embedded_lyrics, t.has_sidecar_lyrics, t.is_compilation, \
    t.cover_key, t.source, t.is_missing, t.created_at, t.updated_at";

pub(super) const ALBUM_SELECT_COLUMNS: &str = "a.id, a.library_id, a.album_key, \
    a.title, a.album_artist_id, a.album_artist_name, a.year, a.genre, \
    a.disc_count, a.track_count, a.duration_secs, \
    a.is_compilation, a.cover_key, a.created_at, a.updated_at";

/// PostgreSQL SUM(bigint) yields NUMERIC and MySQL yields DECIMAL.
/// Return a signed integer on every backend, just like the stored album duration.
pub(super) fn projected_album_columns(dialect: SqlDialect) -> String {
    let integer = match dialect {
        SqlDialect::Mysql => "SIGNED",
        SqlDialect::Postgresql => "BIGINT",
        SqlDialect::Sqlite => "INTEGER",
    };
    format!(
        "a.id, a.library_id, a.album_key, \
    a.title, a.album_artist_id, a.album_artist_name, a.year, a.genre, \
    MAX(COALESCE(t.disc_number, 1)), COUNT(t.id), CAST(COALESCE(SUM(t.duration_secs), 0) AS {integer}), \
    a.is_compilation, a.cover_key, a.created_at, a.updated_at"
    )
}

pub(super) const ARTIST_SELECT_COLUMNS: &str = "ar.id, ar.name, ar.is_album_artist, \
    ar.is_track_artist, ar.album_count, ar.track_count, ar.cover_key, ar.created_at, ar.updated_at";

pub(super) trait SqlBuilderTrackExt {
    fn bind_track_scope(&mut self, col: &str, allowed: &HashSet<TrackId>) -> String;
}

impl SqlBuilderTrackExt for SqlBuilder {
    fn bind_track_scope(&mut self, col: &str, allowed: &HashSet<TrackId>) -> String {
        self.bind_uuid_set(col, allowed.iter().map(|t| t.0), allowed.len())
    }
}

pub(super) fn append_track_query_conditions(
    b: &mut SqlBuilder,
    conds: &mut Vec<String>,
    allowed: Option<&HashSet<TrackId>>,
    query: &TrackQuery,
) {
    conds.push(b.not_missing("t.is_missing"));
    if let Some(set) = allowed {
        conds.push(b.bind_track_scope("t.id", set));
    }
    if query.exclude_online_tracked {
        conds.push(b.not_online_tracked_cond("t.source"));
    }
    if let Some(lib_id) = query.library_id {
        let p = b.bind_uuid(lib_id.0);
        conds.push(format!("t.library_id = {p}"));
    }
    if let Some(alb_id) = query.album_id {
        let p = b.bind_uuid(alb_id.0);
        conds.push(format!("t.album_id = {p}"));
    }
    if let Some(ar_id) = query.artist_id {
        let p1 = b.bind_uuid(ar_id.0);
        let p2 = b.bind_uuid(ar_id.0);
        conds.push(format!("(t.artist_id = {p1} OR t.album_artist_id = {p2})"));
    }
    if let Some(tag_lower) = query
        .tag
        .as_ref()
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
    {
        let p = b.bind_val(tag_lower);
        conds.push(format!(
            "EXISTS (SELECT 1 FROM music_track_tags tt WHERE tt.track_id = t.id AND tt.tag_lower = {p})"
        ));
    }
    if let Some(genre_lower) = query
        .genre
        .as_ref()
        .map(|g| g.trim().to_lowercase())
        .filter(|g| !g.is_empty())
    {
        let p = b.bind_val(genre_lower);
        conds.push(format!("LOWER(TRIM(COALESCE(t.genre, ''))) = {p}"));
    }
    if let Some(fy) = query.year_from {
        let p = b.bind_val(i64::from(fy));
        conds.push(format!("(t.year IS NOT NULL AND t.year >= {p})"));
    }
    if let Some(ty) = query.year_to {
        let p = b.bind_val(i64::from(ty));
        conds.push(format!("(t.year IS NOT NULL AND t.year <= {p})"));
    }
    if let Some(kw_lower) = query
        .search
        .as_ref()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
    {
        conds.push(b.contains_any_lower(&["t.title", "t.artist_name", "t.album_title"], &kw_lower));
    }
}

pub(super) fn track_order_by_sql(sort_by: TrackSortField, sort_order: SortOrder) -> &'static str {
    match (sort_by, sort_order) {
        (TrackSortField::Title, SortOrder::Asc) => "LOWER(t.title) ASC, t.id ASC",
        (TrackSortField::Title, SortOrder::Desc) => "LOWER(t.title) DESC, t.id DESC",
        (TrackSortField::Artist, SortOrder::Asc) => {
            "LOWER(t.artist_name) ASC, LOWER(t.title) ASC, t.id ASC"
        }
        (TrackSortField::Artist, SortOrder::Desc) => {
            "LOWER(t.artist_name) DESC, LOWER(t.title) DESC, t.id DESC"
        }
        (TrackSortField::Album, SortOrder::Asc) => {
            "LOWER(t.album_title) ASC, COALESCE(t.disc_number, 1) ASC, COALESCE(t.track_number, 4294967295) ASC"
        }
        (TrackSortField::Album, SortOrder::Desc) => {
            "LOWER(t.album_title) DESC, COALESCE(t.disc_number, 1) DESC, COALESCE(t.track_number, 4294967295) DESC"
        }
        (TrackSortField::CreatedAt, SortOrder::Asc) => "t.created_at ASC, t.id ASC",
        (TrackSortField::CreatedAt, SortOrder::Desc) => "t.created_at DESC, t.id DESC",
        (TrackSortField::Year, SortOrder::Asc) => "t.year ASC, LOWER(t.title) ASC",
        (TrackSortField::Year, SortOrder::Desc) => "t.year DESC, LOWER(t.title) DESC",
        (TrackSortField::Duration, SortOrder::Asc) => "t.duration_secs ASC, LOWER(t.title) ASC",
        (TrackSortField::Duration, SortOrder::Desc) => "t.duration_secs DESC, LOWER(t.title) DESC",
        (TrackSortField::TrackOrder, SortOrder::Asc) => {
            "COALESCE(t.disc_number, 1) ASC, COALESCE(t.track_number, 4294967295) ASC, LOWER(t.title) ASC"
        }
        (TrackSortField::TrackOrder, SortOrder::Desc) => {
            "COALESCE(t.disc_number, 1) DESC, COALESCE(t.track_number, 4294967295) DESC, LOWER(t.title) DESC"
        }
    }
}

pub(super) fn row_to_track(row: &SqlValue) -> DomainResult<Track> {
    let f = row_fields(row)?;
    if f.len() < 30 {
        return Err(DomainError::Persistence(format!(
            "expected 30 music_tracks columns, got {}",
            f.len()
        )));
    }
    let format_raw = val_string(&f[18])?;
    let format = format_raw
        .parse::<AudioFormat>()
        .unwrap_or(AudioFormat::Mp3);
    let rg_json = val_string(&f[21])?;
    let replay_gain: ReplayGain = serde_json::from_str(&rg_json).unwrap_or_default();
    let source_json = val_string(&f[26])?;
    let source: TrackSource = serde_json::from_str(&source_json)
        .map_err(|e| DomainError::Persistence(format!("corrupt track source json: {e}")))?;

    Ok(Track {
        id: TrackId(val_uuid(&f[0])?),
        library_id: LibraryId(val_uuid(&f[1])?),
        album_id: AlbumId(val_uuid(&f[2])?),
        artist_id: ArtistId(val_uuid(&f[3])?),
        album_artist_id: ArtistId(val_uuid(&f[4])?),
        title: val_string(&f[5])?,
        artist_name: val_string(&f[6])?,
        album_artist_name: val_string(&f[7])?,
        album_title: val_string(&f[8])?,
        track_number: val_opt_i64(&f[9])?.and_then(|n| u32::try_from(n).ok()),
        disc_number: val_opt_i64(&f[10])?.and_then(|n| u32::try_from(n).ok()),
        year: val_opt_i64(&f[11])?.and_then(|y| i32::try_from(y).ok()),
        genre: val_opt_string(&f[12])?,
        duration_secs: u32::try_from(val_i64(&f[13])?.max(0)).unwrap_or(0),
        bit_rate_kbps: val_opt_i64(&f[14])?.and_then(|b| u32::try_from(b).ok()),
        sample_rate_hz: val_opt_i64(&f[15])?.and_then(|s| u32::try_from(s).ok()),
        bit_depth: val_opt_i64(&f[16])?.and_then(|d| u16::try_from(d).ok()),
        channels: val_opt_i64(&f[17])?.and_then(|c| u8::try_from(c).ok()),
        format,
        file_size: u64::try_from(val_i64(&f[19])?.max(0)).unwrap_or(0),
        file_hash: val_string(&f[20])?,
        replay_gain,
        has_embedded_lyrics: val_bool(&f[22])?,
        has_sidecar_lyrics: val_bool(&f[23])?,
        is_compilation: val_bool(&f[24])?,
        cover_key: val_opt_string(&f[25])?,
        source,
        is_missing: val_bool(&f[27])?,
        created_at: val_timestamp(&f[28])?,
        updated_at: val_timestamp(&f[29])?,
    })
}

pub(super) fn row_to_projected_album(row: &SqlValue) -> DomainResult<Album> {
    let f = row_fields(row)?;
    if f.len() < 15 {
        return Err(DomainError::Persistence(format!(
            "expected 15 music_albums columns, got {}",
            f.len()
        )));
    }
    Ok(Album {
        id: AlbumId(val_uuid(&f[0])?),
        library_id: LibraryId(val_uuid(&f[1])?),
        album_key: val_string(&f[2])?,
        title: val_string(&f[3])?,
        album_artist_id: ArtistId(val_uuid(&f[4])?),
        album_artist_name: val_string(&f[5])?,
        year: val_opt_i64(&f[6])?.and_then(|y| i32::try_from(y).ok()),
        genre: val_opt_string(&f[7])?,
        disc_count: u32::try_from(val_i64(&f[8])?.max(1)).unwrap_or(1),
        track_count: u32::try_from(val_i64(&f[9])?.max(0)).unwrap_or(0),
        duration_secs: u32::try_from(val_i64(&f[10])?.max(0)).unwrap_or(0),
        is_compilation: val_bool(&f[11])?,
        cover_key: val_opt_string(&f[12])?,
        created_at: val_timestamp(&f[13])?,
        updated_at: val_timestamp(&f[14])?,
    })
}

pub(super) fn row_to_projected_artist(row: &SqlValue) -> DomainResult<Artist> {
    let f = row_fields(row)?;
    if f.len() < 9 {
        return Err(DomainError::Persistence(format!(
            "expected 9 music_artists columns, got {}",
            f.len()
        )));
    }
    Ok(Artist {
        id: ArtistId(val_uuid(&f[0])?),
        name: val_string(&f[1])?,
        is_album_artist: val_bool(&f[2])?,
        is_track_artist: val_bool(&f[3])?,
        album_count: u32::try_from(val_i64(&f[4])?.max(0)).unwrap_or(0),
        track_count: u32::try_from(val_i64(&f[5])?.max(0)).unwrap_or(0),
        cover_key: val_opt_string(&f[6])?,
        created_at: val_timestamp(&f[7])?,
        updated_at: val_timestamp(&f[8])?,
    })
}
