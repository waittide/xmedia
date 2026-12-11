use std::collections::{HashMap, HashSet};

use jiff::Timestamp;
use xmedia_core::domain::error::DomainResult;

use super::SqlxMusicCatalogRepository;
use super::sql::{SqlBuilder, row_fields, val_i64, val_string, val_uuid};
use crate::domain::catalog::{MusicTagStat, TrackId};

impl SqlxMusicCatalogRepository {
    pub(super) async fn list_tags_impl(&self) -> DomainResult<Vec<MusicTagStat>> {
        let mut b = SqlBuilder::new(&self.db);
        let not_missing = b.not_missing("t.is_missing");
        let sql = format!(
            "SELECT MIN(tt.tag), COUNT(*) \
             FROM music_track_tags tt INNER JOIN music_tracks t ON t.id = tt.track_id \
             WHERE {not_missing} \
             GROUP BY tt.tag_lower \
             ORDER BY COUNT(*) DESC, tt.tag_lower ASC"
        );
        let rows = b.exec_rows(sql, &self.db).await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            let f = row_fields(row)?;
            if f.len() >= 2 {
                out.push(MusicTagStat {
                    name: val_string(&f[0])?,
                    song_count: u64::try_from(val_i64(&f[1])?.max(0)).unwrap_or(0),
                });
            }
        }
        Ok(out)
    }

    pub(super) async fn get_tags_for_tracks_impl(
        &self,
        track_ids: &[TrackId],
    ) -> DomainResult<HashMap<TrackId, Vec<String>>> {
        if track_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let mut map: HashMap<TrackId, Vec<String>> = HashMap::new();
        for chunk in track_ids.chunks(500) {
            let mut b = SqlBuilder::new(&self.db);
            let scope = b.bind_uuid_set("track_id", chunk.iter().map(|i| i.0), chunk.len());
            let sql = format!("SELECT track_id, tag FROM music_track_tags WHERE {scope}");
            let rows = b.exec_rows(sql, &self.db).await?;
            for row in &rows {
                let f = row_fields(row)?;
                if f.len() >= 2 {
                    let tid = TrackId(val_uuid(&f[0])?);
                    let tag = val_string(&f[1])?;
                    map.entry(tid).or_default().push(tag);
                }
            }
        }
        for list in map.values_mut() {
            list.sort_by_key(|t| t.to_lowercase());
        }
        Ok(map)
    }

    pub(super) async fn set_track_tags_impl(
        &self,
        track_id: TrackId,
        tags: Vec<String>,
    ) -> DomainResult<Vec<String>> {
        let mut del = SqlBuilder::new(&self.db);
        let p_tid = del.bind_uuid(track_id.0);
        del.exec_stmt(
            format!("DELETE FROM music_track_tags WHERE track_id = {p_tid}"),
            &self.db,
        )
        .await?;

        let now = Timestamp::now();
        let mut seen = HashSet::new();
        let mut saved = Vec::new();
        for raw in tags {
            let clean = raw.trim();
            if clean.is_empty() {
                continue;
            }
            let lower = clean.to_lowercase();
            if !seen.insert(lower.clone()) {
                continue;
            }
            let key = format!("{}:{}", track_id.0, lower);
            let mut b = SqlBuilder::new(&self.db);
            let p_key = b.bind_str(key);
            let p_track = b.bind_uuid(track_id.0);
            let p_lower = b.bind_str(lower);
            let p_tag = b.bind_str(clean);
            let p_ts = b.bind_timestamp(now);
            let sql = format!(
                "INSERT INTO music_track_tags (composite_key, track_id, tag_lower, tag, created_at) \
                 VALUES ({p_key}, {p_track}, {p_lower}, {p_tag}, {p_ts})"
            );
            b.exec_stmt(sql, &self.db).await?;
            saved.push(clean.to_string());
        }
        saved.sort_by_key(|t| t.to_lowercase());
        Ok(saved)
    }
}
