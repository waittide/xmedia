use jiff::Timestamp;
use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::user::UserId;
use xmedia_core::infra::persistence::sql::{
    SqlBuilder, SqlValue, row_fields, val_i64, val_json, val_opt_string, val_opt_uuid, val_string,
    val_timestamp, val_uuid,
};

use super::SqlxMusicCollectionRepository;
use crate::domain::catalog::{AlbumId, TrackId};
use crate::domain::collection::{
    AudioBookmark, PlayQueue, RatingEntry, ScrobbleEntry, StarTargetKind, StarredEntry,
    TrackPlayStat,
};

fn row_to_bookmark(row: &SqlValue) -> DomainResult<AudioBookmark> {
    let f = row_fields(row)?;
    if f.len() < 6 {
        return Err(DomainError::Persistence(format!(
            "expected 6 music_bookmarks columns, got {}",
            f.len()
        )));
    }
    Ok(AudioBookmark {
        user_id: UserId(val_uuid(&f[0])?),
        track_id: TrackId(val_uuid(&f[1])?),
        position_ms: u64::try_from(val_i64(&f[2])?.max(0)).unwrap_or(0),
        comment: val_opt_string(&f[3])?,
        created_at: val_timestamp(&f[4])?,
        updated_at: val_timestamp(&f[5])?,
    })
}

impl SqlxMusicCollectionRepository {
    pub(super) async fn set_starred_impl(
        &self,
        user_id: UserId,
        kind: StarTargetKind,
        target_id: Uuid,
        starred_at: Timestamp,
    ) -> DomainResult<()> {
        let key = format!("{}:{kind}:{target_id}", user_id.0);
        let mut probe = SqlBuilder::new(&self.db);
        let p_probe = probe.bind_str(&key);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM music_starred_items WHERE star_key = {p_probe} LIMIT 1"),
                &self.db,
            )
            .await?
            .is_some();
        if !exists {
            let mut b = SqlBuilder::new(&self.db);
            let p_key = b.bind_str(key);
            let p_uid = b.bind_uuid(user_id.0);
            let p_kind = b.bind_str(kind.to_string());
            let p_tid = b.bind_uuid(target_id);
            let p_ts = b.bind_timestamp(starred_at);
            let sql = format!(
                "INSERT INTO music_starred_items (star_key, user_id, kind, target_id, starred_at) \
                 VALUES ({p_key}, {p_uid}, {p_kind}, {p_tid}, {p_ts})"
            );
            b.exec_stmt(sql, &self.db).await?;
        }
        Ok(())
    }

    pub(super) async fn unset_starred_impl(
        &self,
        user_id: UserId,
        kind: StarTargetKind,
        target_id: Uuid,
    ) -> DomainResult<()> {
        let key = format!("{}:{kind}:{target_id}", user_id.0);
        let mut b = SqlBuilder::new(&self.db);
        let p_key = b.bind_str(key);
        b.exec_stmt(
            format!("DELETE FROM music_starred_items WHERE star_key = {p_key}"),
            &self.db,
        )
        .await
    }

    pub(super) async fn list_starred_impl(
        &self,
        user_id: UserId,
        kind: Option<StarTargetKind>,
    ) -> DomainResult<Vec<StarredEntry>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let sql = if let Some(k) = kind {
            let p_kind = b.bind_str(k.to_string());
            format!(
                "SELECT user_id, kind, target_id, starred_at FROM music_starred_items \
                 WHERE user_id = {p_uid} AND kind = {p_kind}"
            )
        } else {
            format!(
                "SELECT user_id, kind, target_id, starred_at FROM music_starred_items \
                 WHERE user_id = {p_uid}"
            )
        };
        let rows = b.exec_rows(sql, &self.db).await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            let f = row_fields(row)?;
            if f.len() < 4 {
                continue;
            }
            let parsed = val_string(&f[1])?.parse::<StarTargetKind>()?;
            out.push(StarredEntry {
                user_id: UserId(val_uuid(&f[0])?),
                kind: parsed,
                target_id: val_uuid(&f[2])?,
                starred_at: val_timestamp(&f[3])?,
            });
        }
        Ok(out)
    }

    pub(super) async fn set_rating_impl(
        &self,
        user_id: UserId,
        kind: StarTargetKind,
        target_id: Uuid,
        rating: u8,
    ) -> DomainResult<()> {
        let key = format!("{}:{kind}:{target_id}", user_id.0);
        let now = Timestamp::now();
        let mut probe = SqlBuilder::new(&self.db);
        let p_probe = probe.bind_str(&key);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM music_ratings WHERE rating_key = {p_probe} LIMIT 1"),
                &self.db,
            )
            .await?
            .is_some();

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_rating = b.bind_i64(i64::from(rating));
            let p_upd = b.bind_timestamp(now);
            let p_key = b.bind_str(key);
            let sql = format!(
                "UPDATE music_ratings SET rating = {p_rating}, updated_at = {p_upd} \
                 WHERE rating_key = {p_key}"
            );
            b.exec_stmt(sql, &self.db).await?;
        } else {
            let p_key = b.bind_str(key);
            let p_uid = b.bind_uuid(user_id.0);
            let p_kind = b.bind_str(kind.to_string());
            let p_tid = b.bind_uuid(target_id);
            let p_rating = b.bind_i64(i64::from(rating));
            let p_upd = b.bind_timestamp(now);
            let sql = format!(
                "INSERT INTO music_ratings \
                 (rating_key, user_id, kind, target_id, rating, updated_at) \
                 VALUES ({p_key}, {p_uid}, {p_kind}, {p_tid}, {p_rating}, {p_upd})"
            );
            b.exec_stmt(sql, &self.db).await?;
        }
        Ok(())
    }

    pub(super) async fn remove_rating_impl(
        &self,
        user_id: UserId,
        kind: StarTargetKind,
        target_id: Uuid,
    ) -> DomainResult<()> {
        let key = format!("{}:{kind}:{target_id}", user_id.0);
        let mut b = SqlBuilder::new(&self.db);
        let p_key = b.bind_str(key);
        b.exec_stmt(
            format!("DELETE FROM music_ratings WHERE rating_key = {p_key}"),
            &self.db,
        )
        .await
    }

    pub(super) async fn list_user_ratings_impl(
        &self,
        user_id: UserId,
    ) -> DomainResult<Vec<RatingEntry>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let sql = format!(
            "SELECT user_id, kind, target_id, rating, updated_at FROM music_ratings \
             WHERE user_id = {p_uid}"
        );
        let rows = b.exec_rows(sql, &self.db).await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            let f = row_fields(row)?;
            if f.len() < 5 {
                continue;
            }
            out.push(RatingEntry {
                user_id: UserId(val_uuid(&f[0])?),
                kind: val_string(&f[1])?.parse::<StarTargetKind>()?,
                target_id: val_uuid(&f[2])?,
                rating: u8::try_from(val_i64(&f[3])?.clamp(1, 5)).unwrap_or(5),
                updated_at: val_timestamp(&f[4])?,
            });
        }
        Ok(out)
    }

    pub(super) async fn record_play_impl(
        &self,
        user_id: UserId,
        track_id: TrackId,
        album_id: AlbumId,
        played_at: Timestamp,
    ) -> DomainResult<TrackPlayStat> {
        let stat_key = format!("{}:{}", user_id.0, track_id.0);
        let existing = {
            let mut probe = SqlBuilder::new(&self.db);
            let p_key = probe.bind_str(&stat_key);
            probe
                .exec_optional_row(
                    format!(
                        "SELECT play_count, last_played_at FROM music_play_stats \
                         WHERE stat_key = {p_key} LIMIT 1"
                    ),
                    &self.db,
                )
                .await?
        };

        let (new_count, effective_last_played) = if let Some(row) = existing {
            let f = row_fields(&row)?;
            let prev_count = val_i64(&f[0])?;
            let prev_last_played = val_timestamp(&f[1])?;
            let next = prev_count.saturating_add(1);
            let latest = played_at.max(prev_last_played);
            let mut b = SqlBuilder::new(&self.db);
            let p_alb = b.bind_uuid(album_id.0);
            let p_cnt = b.bind_i64(next);
            let p_ts = b.bind_timestamp(latest);
            let p_key = b.bind_str(&stat_key);
            let sql = format!(
                "UPDATE music_play_stats SET album_id = {p_alb}, play_count = {p_cnt}, \
                 last_played_at = {p_ts} WHERE stat_key = {p_key}"
            );
            b.exec_stmt(sql, &self.db).await?;
            (u64::try_from(next.max(1)).unwrap_or(1), latest)
        } else {
            let mut b = SqlBuilder::new(&self.db);
            let p_key = b.bind_str(stat_key);
            let p_uid = b.bind_uuid(user_id.0);
            let p_tid = b.bind_uuid(track_id.0);
            let p_alb = b.bind_uuid(album_id.0);
            let p_cnt = b.bind_i64(1);
            let p_ts = b.bind_timestamp(played_at);
            let sql = format!(
                "INSERT INTO music_play_stats \
                 (stat_key, user_id, track_id, album_id, play_count, last_played_at) \
                 VALUES ({p_key}, {p_uid}, {p_tid}, {p_alb}, {p_cnt}, {p_ts})"
            );
            b.exec_stmt(sql, &self.db).await?;
            (1, played_at)
        };

        let mut sb = SqlBuilder::new(&self.db);
        let p_id = sb.bind_uuid(Uuid::now_v7());
        let p_uid = sb.bind_uuid(user_id.0);
        let p_tid = sb.bind_uuid(track_id.0);
        let p_ts = sb.bind_timestamp(played_at);
        let sql = format!(
            "INSERT INTO music_scrobbles (id, user_id, track_id, played_at) \
             VALUES ({p_id}, {p_uid}, {p_tid}, {p_ts})"
        );
        sb.exec_stmt(sql, &self.db).await?;

        Ok(TrackPlayStat {
            user_id,
            track_id,
            album_id,
            play_count: new_count,
            last_played_at: effective_last_played,
        })
    }

    pub(super) async fn upsert_play_stat_impl(&self, stat: &TrackPlayStat) -> DomainResult<()> {
        let stat_key = format!("{}:{}", stat.user_id.0, stat.track_id.0);
        let count_i64 = i64::try_from(stat.play_count).unwrap_or(i64::MAX);
        let mut probe = SqlBuilder::new(&self.db);
        let p_probe = probe.bind_str(&stat_key);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM music_play_stats WHERE stat_key = {p_probe} LIMIT 1"),
                &self.db,
            )
            .await?
            .is_some();

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_alb = b.bind_uuid(stat.album_id.0);
            let p_cnt = b.bind_i64(count_i64);
            let p_ts = b.bind_timestamp(stat.last_played_at);
            let p_key = b.bind_str(stat_key);
            let sql = format!(
                "UPDATE music_play_stats SET album_id = {p_alb}, play_count = {p_cnt}, \
                 last_played_at = {p_ts} WHERE stat_key = {p_key}"
            );
            b.exec_stmt(sql, &self.db).await?;
        } else {
            let p_key = b.bind_str(stat_key);
            let p_uid = b.bind_uuid(stat.user_id.0);
            let p_tid = b.bind_uuid(stat.track_id.0);
            let p_alb = b.bind_uuid(stat.album_id.0);
            let p_cnt = b.bind_i64(count_i64);
            let p_ts = b.bind_timestamp(stat.last_played_at);
            let sql = format!(
                "INSERT INTO music_play_stats \
                 (stat_key, user_id, track_id, album_id, play_count, last_played_at) \
                 VALUES ({p_key}, {p_uid}, {p_tid}, {p_alb}, {p_cnt}, {p_ts})"
            );
            b.exec_stmt(sql, &self.db).await?;
        }
        Ok(())
    }

    pub(super) async fn list_user_play_stats_impl(
        &self,
        user_id: UserId,
    ) -> DomainResult<Vec<TrackPlayStat>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let sql = format!(
            "SELECT user_id, track_id, album_id, play_count, last_played_at FROM music_play_stats \
             WHERE user_id = {p_uid}"
        );
        let rows = b.exec_rows(sql, &self.db).await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            let f = row_fields(row)?;
            if f.len() < 5 {
                continue;
            }
            out.push(TrackPlayStat {
                user_id: UserId(val_uuid(&f[0])?),
                track_id: TrackId(val_uuid(&f[1])?),
                album_id: AlbumId(val_uuid(&f[2])?),
                play_count: u64::try_from(val_i64(&f[3])?.max(0)).unwrap_or(0),
                last_played_at: val_timestamp(&f[4])?,
            });
        }
        Ok(out)
    }

    pub(super) async fn list_recent_scrobbles_impl(
        &self,
        user_id: UserId,
        limit: u32,
    ) -> DomainResult<Vec<ScrobbleEntry>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let p_lim = b.bind_i64(i64::from(limit));
        let sql = format!(
            "SELECT id, user_id, track_id, played_at FROM music_scrobbles \
             WHERE user_id = {p_uid} ORDER BY played_at DESC LIMIT {p_lim}"
        );
        let rows = b.exec_rows(sql, &self.db).await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            let f = row_fields(row)?;
            if f.len() < 4 {
                continue;
            }
            out.push(ScrobbleEntry {
                id: val_uuid(&f[0])?,
                user_id: UserId(val_uuid(&f[1])?),
                track_id: TrackId(val_uuid(&f[2])?),
                played_at: val_timestamp(&f[3])?,
            });
        }
        Ok(out)
    }

    pub(super) async fn get_play_queue_impl(
        &self,
        user_id: UserId,
    ) -> DomainResult<Option<PlayQueue>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let sql = format!(
            "SELECT user_id, track_ids, current_track_id, position_ms, changed_by, updated_at \
             FROM music_play_queues WHERE user_id = {p_uid} LIMIT 1"
        );
        let Some(row) = b.exec_optional_row(sql, &self.db).await? else {
            return Ok(None);
        };
        let f = row_fields(&row)?;
        if f.len() < 6 {
            return Err(DomainError::Persistence(format!(
                "expected 6 music_play_queues columns, got {}",
                f.len()
            )));
        }
        Ok(Some(PlayQueue {
            user_id: UserId(val_uuid(&f[0])?),
            track_ids: val_json(&f[1])?,
            current_track_id: val_opt_uuid(&f[2])?.map(TrackId),
            position_ms: u64::try_from(val_i64(&f[3])?.max(0)).unwrap_or(0),
            changed_by: val_string(&f[4])?,
            updated_at: val_timestamp(&f[5])?,
        }))
    }

    pub(super) async fn save_play_queue_impl(&self, queue: &PlayQueue) -> DomainResult<()> {
        let mut probe = SqlBuilder::new(&self.db);
        let p_probe = probe.bind_uuid(queue.user_id.0);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM music_play_queues WHERE user_id = {p_probe} LIMIT 1"),
                &self.db,
            )
            .await?
            .is_some();

        let pos = i64::try_from(queue.position_ms).unwrap_or(i64::MAX);
        let cur = queue.current_track_id.map(|t| t.0);
        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_tracks = b.bind_json(&queue.track_ids)?;
            let p_cur = b.bind_opt_uuid(cur);
            let p_pos = b.bind_i64(pos);
            let p_by = b.bind_str(&queue.changed_by);
            let p_upd = b.bind_timestamp(queue.updated_at);
            let p_uid = b.bind_uuid(queue.user_id.0);
            let sql = format!(
                "UPDATE music_play_queues SET track_ids = {p_tracks}, current_track_id = {p_cur}, \
                 position_ms = {p_pos}, changed_by = {p_by}, updated_at = {p_upd} \
                 WHERE user_id = {p_uid}"
            );
            b.exec_stmt(sql, &self.db).await?;
        } else {
            let p_uid = b.bind_uuid(queue.user_id.0);
            let p_tracks = b.bind_json(&queue.track_ids)?;
            let p_cur = b.bind_opt_uuid(cur);
            let p_pos = b.bind_i64(pos);
            let p_by = b.bind_str(&queue.changed_by);
            let p_upd = b.bind_timestamp(queue.updated_at);
            let sql = format!(
                "INSERT INTO music_play_queues \
                 (user_id, track_ids, current_track_id, position_ms, changed_by, updated_at) \
                 VALUES ({p_uid}, {p_tracks}, {p_cur}, {p_pos}, {p_by}, {p_upd})"
            );
            b.exec_stmt(sql, &self.db).await?;
        }
        Ok(())
    }

    pub(super) async fn list_bookmarks_impl(
        &self,
        user_id: UserId,
    ) -> DomainResult<Vec<AudioBookmark>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let sql = format!(
            "SELECT user_id, track_id, position_ms, comment, created_at, updated_at \
             FROM music_bookmarks WHERE user_id = {p_uid} ORDER BY updated_at DESC"
        );
        let rows = b.exec_rows(sql, &self.db).await?;
        rows.iter().map(row_to_bookmark).collect()
    }

    pub(super) async fn get_bookmark_impl(
        &self,
        user_id: UserId,
        track_id: TrackId,
    ) -> DomainResult<Option<AudioBookmark>> {
        let key = format!("{}:{}", user_id.0, track_id.0);
        let mut b = SqlBuilder::new(&self.db);
        let p_key = b.bind_str(key);
        let sql = format!(
            "SELECT user_id, track_id, position_ms, comment, created_at, updated_at \
             FROM music_bookmarks WHERE bookmark_key = {p_key} LIMIT 1"
        );
        let row = b.exec_optional_row(sql, &self.db).await?;
        row.as_ref().map(row_to_bookmark).transpose()
    }

    pub(super) async fn save_bookmark_impl(&self, bookmark: &AudioBookmark) -> DomainResult<()> {
        let key = format!("{}:{}", bookmark.user_id.0, bookmark.track_id.0);
        let mut probe = SqlBuilder::new(&self.db);
        let p_probe = probe.bind_str(&key);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM music_bookmarks WHERE bookmark_key = {p_probe} LIMIT 1"),
                &self.db,
            )
            .await?
            .is_some();

        let pos = i64::try_from(bookmark.position_ms).unwrap_or(i64::MAX);
        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_pos = b.bind_i64(pos);
            let p_comment = b.bind_opt_str(bookmark.comment.as_deref());
            let p_upd = b.bind_timestamp(bookmark.updated_at);
            let p_key = b.bind_str(key);
            let sql = format!(
                "UPDATE music_bookmarks SET position_ms = {p_pos}, comment = {p_comment}, \
                 updated_at = {p_upd} WHERE bookmark_key = {p_key}"
            );
            b.exec_stmt(sql, &self.db).await?;
        } else {
            let p_key = b.bind_str(key);
            let p_uid = b.bind_uuid(bookmark.user_id.0);
            let p_tid = b.bind_uuid(bookmark.track_id.0);
            let p_pos = b.bind_i64(pos);
            let p_comment = b.bind_opt_str(bookmark.comment.as_deref());
            let p_cre = b.bind_timestamp(bookmark.created_at);
            let p_upd = b.bind_timestamp(bookmark.updated_at);
            let sql = format!(
                "INSERT INTO music_bookmarks \
                 (bookmark_key, user_id, track_id, position_ms, comment, created_at, updated_at) \
                 VALUES ({p_key}, {p_uid}, {p_tid}, {p_pos}, {p_comment}, {p_cre}, {p_upd})"
            );
            b.exec_stmt(sql, &self.db).await?;
        }
        Ok(())
    }

    pub(super) async fn delete_bookmark_impl(
        &self,
        user_id: UserId,
        track_id: TrackId,
    ) -> DomainResult<()> {
        let key = format!("{}:{}", user_id.0, track_id.0);
        let mut b = SqlBuilder::new(&self.db);
        let p_key = b.bind_str(key);
        b.exec_stmt(
            format!("DELETE FROM music_bookmarks WHERE bookmark_key = {p_key}"),
            &self.db,
        )
        .await
    }

    pub(super) async fn delete_by_user_impl(&self, user_id: UserId) -> DomainResult<()> {
        for (table, col) in [
            ("music_playlists", "owner_id"),
            ("music_starred_items", "user_id"),
            ("music_ratings", "user_id"),
            ("music_play_stats", "user_id"),
            ("music_scrobbles", "user_id"),
            ("music_play_queues", "user_id"),
            ("music_bookmarks", "user_id"),
        ] {
            let mut b = SqlBuilder::new(&self.db);
            let p_uid = b.bind_uuid(user_id.0);
            b.exec_stmt(
                format!("DELETE FROM {table} WHERE {col} = {p_uid}"),
                &self.db,
            )
            .await?;
        }
        Ok(())
    }

    pub(super) async fn delete_by_user_and_track_impl(
        &self,
        user_id: UserId,
        track_id: TrackId,
    ) -> DomainResult<()> {
        let now = Timestamp::now();
        let pl_rows = {
            let mut b = SqlBuilder::new(&self.db);
            let p_uid = b.bind_uuid(user_id.0);
            b.exec_rows(
                format!("SELECT id, track_ids FROM music_playlists WHERE owner_id = {p_uid}"),
                &self.db,
            )
            .await?
        };
        for row in &pl_rows {
            let f = row_fields(row)?;
            if f.len() < 2 {
                continue;
            }
            let pl_id = val_uuid(&f[0])?;
            let tids: Vec<TrackId> = val_json(&f[1])?;
            if tids.contains(&track_id) {
                let filtered: Vec<TrackId> =
                    tids.into_iter().filter(|&id| id != track_id).collect();
                let mut ub = SqlBuilder::new(&self.db);
                let p_tracks = ub.bind_json(&filtered)?;
                let p_upd = ub.bind_timestamp(now);
                let p_id = ub.bind_uuid(pl_id);
                ub.exec_stmt(
                    format!(
                        "UPDATE music_playlists SET track_ids = {p_tracks}, updated_at = {p_upd} \
                         WHERE id = {p_id}"
                    ),
                    &self.db,
                )
                .await?;
            }
        }

        let queue_row = {
            let mut b = SqlBuilder::new(&self.db);
            let p_uid = b.bind_uuid(user_id.0);
            b.exec_optional_row(
                format!(
                    "SELECT track_ids, current_track_id, position_ms FROM music_play_queues \
                     WHERE user_id = {p_uid} LIMIT 1"
                ),
                &self.db,
            )
            .await?
        };
        if let Some(row) = queue_row {
            let f = row_fields(&row)?;
            if f.len() >= 3 {
                let tids: Vec<TrackId> = val_json(&f[0])?;
                let cur = val_opt_uuid(&f[1])?;
                let pos = val_i64(&f[2])?;
                let has_in_list = tids.contains(&track_id);
                let is_current = cur == Some(track_id.0);
                if has_in_list || is_current {
                    let filtered: Vec<TrackId> =
                        tids.into_iter().filter(|&id| id != track_id).collect();
                    let next_current = if is_current {
                        filtered.first().map(|id| id.0)
                    } else {
                        cur
                    };
                    let next_position = if is_current { 0 } else { pos };
                    let mut ub = SqlBuilder::new(&self.db);
                    let p_tracks = ub.bind_json(&filtered)?;
                    let p_cur = ub.bind_opt_uuid(next_current);
                    let p_pos = ub.bind_i64(next_position);
                    let p_upd = ub.bind_timestamp(now);
                    let p_uid = ub.bind_uuid(user_id.0);
                    ub.exec_stmt(
                        format!(
                            "UPDATE music_play_queues SET track_ids = {p_tracks}, \
                             current_track_id = {p_cur}, position_ms = {p_pos}, \
                             updated_at = {p_upd} WHERE user_id = {p_uid}"
                        ),
                        &self.db,
                    )
                    .await?;
                }
            }
        }

        let bm_key = format!("{}:{}", user_id.0, track_id.0);
        {
            let mut b = SqlBuilder::new(&self.db);
            let p = b.bind_str(bm_key);
            b.exec_stmt(
                format!("DELETE FROM music_bookmarks WHERE bookmark_key = {p}"),
                &self.db,
            )
            .await?;
        }
        let stat_key = format!("{}:{}", user_id.0, track_id.0);
        {
            let mut b = SqlBuilder::new(&self.db);
            let p = b.bind_str(stat_key);
            b.exec_stmt(
                format!("DELETE FROM music_play_stats WHERE stat_key = {p}"),
                &self.db,
            )
            .await?;
        }
        {
            let mut b = SqlBuilder::new(&self.db);
            let p_uid = b.bind_uuid(user_id.0);
            let p_tid = b.bind_uuid(track_id.0);
            b.exec_stmt(
                format!(
                    "DELETE FROM music_scrobbles WHERE user_id = {p_uid} AND track_id = {p_tid}"
                ),
                &self.db,
            )
            .await?;
        }
        let star_key = format!("{}:{}:{}", user_id.0, StarTargetKind::Track, track_id.0);
        {
            let mut b = SqlBuilder::new(&self.db);
            let p = b.bind_str(star_key);
            b.exec_stmt(
                format!("DELETE FROM music_starred_items WHERE star_key = {p}"),
                &self.db,
            )
            .await?;
        }
        let rating_key = format!("{}:{}:{}", user_id.0, StarTargetKind::Track, track_id.0);
        {
            let mut b = SqlBuilder::new(&self.db);
            let p = b.bind_str(rating_key);
            b.exec_stmt(
                format!("DELETE FROM music_ratings WHERE rating_key = {p}"),
                &self.db,
            )
            .await?;
        }
        Ok(())
    }
}
