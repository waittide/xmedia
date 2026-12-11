use std::collections::HashSet;

use async_trait::async_trait;
use jiff::Timestamp;
use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::user::UserId;
use xmedia_core::infra::persistence::Db;
use xmedia_core::infra::persistence::sql::{
    SqlBuilder, SqlValue, prune_json_uuid_shelf_column, row_fields, val_bool, val_i64, val_json,
    val_opt_i64, val_opt_string, val_string, val_timestamp, val_uuid,
};

use crate::domain::id::{ShowId, VideoId, VideoShelfId};
use crate::domain::repository::{
    ProgressScope, VideoShelfScope, VideoWatchMutation, VideoWatchPurge, VideoWatchRepository,
};
use crate::domain::watch::{VideoFavoriteEntry, VideoFavoriteKind, VideoShelf, WatchProgress};

const PROGRESS_COLS: &str = "user_id, video_id, position_ms, duration_secs, completed, \
    selected_audio_stream, selected_subtitle, updated_at";

const FAVORITE_COLS: &str = "user_id, kind, target_id, created_at";

const SHELF_COLS: &str = "id, user_id, name, description, video_ids, created_at, updated_at";

#[derive(Clone)]
pub struct SqlxVideoWatchRepository {
    db: Db,
}

impl SqlxVideoWatchRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    fn progress_row_to_domain(row: &SqlValue) -> DomainResult<WatchProgress> {
        let f = row_fields(row)?;
        if f.len() < 8 {
            return Err(DomainError::Persistence(
                "short video_watch_progress row".into(),
            ));
        }
        Ok(WatchProgress {
            user_id: UserId(val_uuid(&f[0])?),
            video_id: VideoId(val_uuid(&f[1])?),
            position_secs: (val_i64(&f[2])?.max(0) as f64) / 1000.0,
            duration_secs: u32::try_from(val_i64(&f[3])?.max(0)).unwrap_or(0),
            completed: val_bool(&f[4])?,
            selected_audio_stream: val_opt_i64(&f[5])?.and_then(|v| u32::try_from(v).ok()),
            selected_subtitle: val_opt_string(&f[6])?,
            updated_at: val_timestamp(&f[7])?,
        })
    }

    fn favorite_row_to_domain(row: &SqlValue) -> DomainResult<VideoFavoriteEntry> {
        let f = row_fields(row)?;
        if f.len() < 4 {
            return Err(DomainError::Persistence("short video_favorites row".into()));
        }
        Ok(VideoFavoriteEntry {
            user_id: UserId(val_uuid(&f[0])?),
            kind: val_string(&f[1])?.parse::<VideoFavoriteKind>()?,
            target_id: val_uuid(&f[2])?,
            created_at: val_timestamp(&f[3])?,
        })
    }

    fn shelf_row_to_domain(row: &SqlValue) -> DomainResult<VideoShelf> {
        let f = row_fields(row)?;
        if f.len() < 7 {
            return Err(DomainError::Persistence("short video_shelves row".into()));
        }
        Ok(VideoShelf {
            id: VideoShelfId(val_uuid(&f[0])?),
            user_id: UserId(val_uuid(&f[1])?),
            name: val_string(&f[2])?,
            description: val_string(&f[3])?,
            video_ids: val_json(&f[4])?,
            created_at: val_timestamp(&f[5])?,
            updated_at: val_timestamp(&f[6])?,
        })
    }

    async fn get_progress_impl(
        &self,
        user_id: UserId,
        video_id: VideoId,
    ) -> DomainResult<Option<WatchProgress>> {
        let key = format!("{}:{}", user_id.0, video_id.0);
        let mut b = SqlBuilder::new(&self.db);
        let p_key = b.bind_str(key);
        let row = b
            .exec_optional_row(
                format!(
                    "SELECT {PROGRESS_COLS} FROM video_watch_progress WHERE progress_key = {p_key} LIMIT 1"
                ),
                &self.db,
            )
            .await?;
        row.as_ref().map(Self::progress_row_to_domain).transpose()
    }

    async fn list_user_progress_impl(&self, user_id: UserId) -> DomainResult<Vec<WatchProgress>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let rows = b
            .exec_rows(
                format!("SELECT {PROGRESS_COLS} FROM video_watch_progress WHERE user_id = {p_uid}"),
                &self.db,
            )
            .await?;
        rows.iter().map(Self::progress_row_to_domain).collect()
    }

    async fn save_progress_impl(&self, p: &WatchProgress) -> DomainResult<()> {
        let key = format!("{}:{}", p.user_id.0, p.video_id.0);
        let mut probe = SqlBuilder::new(&self.db);
        let pk = probe.bind_str(&key);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM video_watch_progress WHERE progress_key = {pk} LIMIT 1"),
                &self.db,
            )
            .await?
            .is_some();

        let pos_ms = (p.position_secs.max(0.0) * 1000.0).round() as i64;
        let dur = i64::from(p.duration_secs);
        let audio = p.selected_audio_stream.map(i64::from);

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_pos = b.bind_i64(pos_ms);
            let p_dur = b.bind_i64(dur);
            let p_comp = b.bind_bool(p.completed);
            let p_audio = b.bind_opt_i64(audio);
            let p_sub = b.bind_opt_str(p.selected_subtitle.as_deref());
            let p_updated = b.bind_timestamp(p.updated_at);
            let p_key = b.bind_str(&key);
            let sql = format!(
                "UPDATE video_watch_progress SET \
                 position_ms = {p_pos}, duration_secs = {p_dur}, completed = {p_comp}, \
                 selected_audio_stream = {p_audio}, selected_subtitle = {p_sub}, updated_at = {p_updated} \
                 WHERE progress_key = {p_key}"
            );
            b.exec_stmt(sql, &self.db).await?;
        } else {
            let p_key = b.bind_str(&key);
            let p_uid = b.bind_uuid(p.user_id.0);
            let p_vid = b.bind_uuid(p.video_id.0);
            let p_pos = b.bind_i64(pos_ms);
            let p_dur = b.bind_i64(dur);
            let p_comp = b.bind_bool(p.completed);
            let p_audio = b.bind_opt_i64(audio);
            let p_sub = b.bind_opt_str(p.selected_subtitle.as_deref());
            let p_updated = b.bind_timestamp(p.updated_at);
            let sql = format!(
                "INSERT INTO video_watch_progress (progress_key, {PROGRESS_COLS}) VALUES (\
                 {p_key}, {p_uid}, {p_vid}, {p_pos}, {p_dur}, {p_comp}, {p_audio}, {p_sub}, {p_updated})"
            );
            b.exec_stmt(sql, &self.db).await?;
        }
        Ok(())
    }

    async fn set_favorite_impl(
        &self,
        user_id: UserId,
        kind: VideoFavoriteKind,
        target_id: Uuid,
    ) -> DomainResult<()> {
        let key = format!("{}:{kind}:{target_id}", user_id.0);
        let mut probe = SqlBuilder::new(&self.db);
        let pk = probe.bind_str(&key);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM video_favorites WHERE fav_key = {pk} LIMIT 1"),
                &self.db,
            )
            .await?
            .is_some();
        if !exists {
            let mut b = SqlBuilder::new(&self.db);
            let p_key = b.bind_str(&key);
            let p_uid = b.bind_uuid(user_id.0);
            let p_kind = b.bind_str(kind.to_string());
            let p_tid = b.bind_uuid(target_id);
            let p_created = b.bind_timestamp(Timestamp::now());
            let sql = format!(
                "INSERT INTO video_favorites (fav_key, {FAVORITE_COLS}) VALUES (\
                 {p_key}, {p_uid}, {p_kind}, {p_tid}, {p_created})"
            );
            b.exec_stmt(sql, &self.db).await?;
        }
        Ok(())
    }

    async fn unset_favorite_impl(
        &self,
        user_id: UserId,
        kind: VideoFavoriteKind,
        target_id: Uuid,
    ) -> DomainResult<()> {
        let key = format!("{}:{kind}:{target_id}", user_id.0);
        let mut b = SqlBuilder::new(&self.db);
        let p_key = b.bind_str(key);
        b.exec_stmt(
            format!("DELETE FROM video_favorites WHERE fav_key = {p_key}"),
            &self.db,
        )
        .await
    }

    async fn save_shelf_impl(&self, s: &VideoShelf) -> DomainResult<()> {
        let mut probe = SqlBuilder::new(&self.db);
        let pid = probe.bind_uuid(s.id.0);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM video_shelves WHERE id = {pid} LIMIT 1"),
                &self.db,
            )
            .await?
            .is_some();

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_name = b.bind_str(&s.name);
            let p_desc = b.bind_str(&s.description);
            let p_vids = b.bind_json(&s.video_ids)?;
            let p_updated = b.bind_timestamp(s.updated_at);
            let p_id = b.bind_uuid(s.id.0);
            let sql = format!(
                "UPDATE video_shelves SET \
                 name = {p_name}, description = {p_desc}, video_ids = {p_vids}, updated_at = {p_updated} \
                 WHERE id = {p_id}"
            );
            b.exec_stmt(sql, &self.db).await?;
        } else {
            let p_id = b.bind_uuid(s.id.0);
            let p_uid = b.bind_uuid(s.user_id.0);
            let p_name = b.bind_str(&s.name);
            let p_desc = b.bind_str(&s.description);
            let p_vids = b.bind_json(&s.video_ids)?;
            let p_created = b.bind_timestamp(s.created_at);
            let p_updated = b.bind_timestamp(s.updated_at);
            let sql = format!(
                "INSERT INTO video_shelves ({SHELF_COLS}) VALUES (\
                 {p_id}, {p_uid}, {p_name}, {p_desc}, {p_vids}, {p_created}, {p_updated})"
            );
            b.exec_stmt(sql, &self.db).await?;
        }
        Ok(())
    }

    async fn delete_video_references_impl(
        &self,
        video_id: VideoId,
        deleted_show_id: Option<ShowId>,
    ) -> DomainResult<()> {
        let mut fb = SqlBuilder::new(&self.db);
        let p_vkind = fb.bind_str("video");
        let p_vid = fb.bind_uuid(video_id.0);
        let fav_sql = if let Some(sid) = deleted_show_id {
            let p_skind = fb.bind_str("show");
            let p_sid = fb.bind_uuid(sid.0);
            format!(
                "DELETE FROM video_favorites WHERE (kind = {p_vkind} AND target_id = {p_vid}) OR (kind = {p_skind} AND target_id = {p_sid})"
            )
        } else {
            format!("DELETE FROM video_favorites WHERE kind = {p_vkind} AND target_id = {p_vid}")
        };
        fb.exec_stmt(fav_sql, &self.db).await?;

        prune_json_uuid_shelf_column(&self.db, "video_shelves", "video_ids", &[video_id.0]).await?;
        Ok(())
    }

    async fn delete_library_references_impl(
        &self,
        video_ids: &[VideoId],
        show_ids: &[ShowId],
    ) -> DomainResult<()> {
        if video_ids.is_empty() && show_ids.is_empty() {
            return Ok(());
        }
        let raw_video_ids: Vec<Uuid> = video_ids.iter().map(|id| id.0).collect();
        let raw_show_ids: Vec<Uuid> = show_ids.iter().map(|id| id.0).collect();

        for chunk in raw_video_ids.chunks(200) {
            let mut pb = SqlBuilder::new(&self.db);
            let in_vids = pb.bind_uuid_set("video_id", chunk.iter().copied(), chunk.len());
            pb.exec_stmt(
                format!("DELETE FROM video_watch_progress WHERE {in_vids}"),
                &self.db,
            )
            .await?;

            let mut fb = SqlBuilder::new(&self.db);
            let p_kind = fb.bind_str("video");
            let in_targets = fb.bind_uuid_set("target_id", chunk.iter().copied(), chunk.len());
            fb.exec_stmt(
                format!("DELETE FROM video_favorites WHERE kind = {p_kind} AND {in_targets}"),
                &self.db,
            )
            .await?;
        }

        for chunk in raw_show_ids.chunks(200) {
            let mut fb = SqlBuilder::new(&self.db);
            let p_kind = fb.bind_str("show");
            let in_targets = fb.bind_uuid_set("target_id", chunk.iter().copied(), chunk.len());
            fb.exec_stmt(
                format!("DELETE FROM video_favorites WHERE kind = {p_kind} AND {in_targets}"),
                &self.db,
            )
            .await?;
        }

        prune_json_uuid_shelf_column(&self.db, "video_shelves", "video_ids", &raw_video_ids)
            .await?;
        Ok(())
    }

    async fn delete_by_user_and_targets_impl(
        &self,
        user_id: UserId,
        video_ids: &[VideoId],
        show_id: Option<ShowId>,
    ) -> DomainResult<()> {
        let video_set: HashSet<VideoId> = video_ids.iter().copied().collect();
        let raw_video_ids: Vec<Uuid> = video_ids.iter().map(|id| id.0).collect();

        for chunk in raw_video_ids.chunks(200) {
            let mut pb = SqlBuilder::new(&self.db);
            let p_uid = pb.bind_uuid(user_id.0);
            let in_vids = pb.bind_uuid_set("video_id", chunk.iter().copied(), chunk.len());
            pb.exec_stmt(
                format!("DELETE FROM video_watch_progress WHERE user_id = {p_uid} AND {in_vids}"),
                &self.db,
            )
            .await?;

            let mut fb = SqlBuilder::new(&self.db);
            let p_uid = fb.bind_uuid(user_id.0);
            let p_kind = fb.bind_str(VideoFavoriteKind::Video.to_string());
            let in_targets = fb.bind_uuid_set("target_id", chunk.iter().copied(), chunk.len());
            fb.exec_stmt(
                format!(
                    "DELETE FROM video_favorites WHERE user_id = {p_uid} AND kind = {p_kind} AND {in_targets}"
                ),
                &self.db,
            )
            .await?;
        }

        if let Some(sid) = show_id {
            let f_key = format!("{}:{}:{}", user_id.0, VideoFavoriteKind::Show, sid.0);
            let mut fb = SqlBuilder::new(&self.db);
            let p_key = fb.bind_str(f_key);
            fb.exec_stmt(
                format!("DELETE FROM video_favorites WHERE fav_key = {p_key}"),
                &self.db,
            )
            .await?;
        }

        if !video_set.is_empty() {
            let mut sb = SqlBuilder::new(&self.db);
            let p_uid = sb.bind_uuid(user_id.0);
            let rows = sb
                .exec_rows(
                    format!("SELECT id, video_ids FROM video_shelves WHERE user_id = {p_uid}"),
                    &self.db,
                )
                .await?;
            let now = Timestamp::now();
            for row in rows {
                let f = row_fields(&row)?;
                if f.len() < 2 {
                    continue;
                }
                let shelf_id = val_uuid(&f[0])?;
                let shelf_video_ids: Vec<VideoId> = val_json(&f[1])?;
                if shelf_video_ids.iter().any(|id| video_set.contains(id)) {
                    let filtered: Vec<VideoId> = shelf_video_ids
                        .into_iter()
                        .filter(|id| !video_set.contains(id))
                        .collect();
                    let mut ub = SqlBuilder::new(&self.db);
                    let p_vids = ub.bind_json(&filtered)?;
                    let p_ts = ub.bind_timestamp(now);
                    let p_id = ub.bind_uuid(shelf_id);
                    ub.exec_stmt(
                        format!(
                            "UPDATE video_shelves SET video_ids = {p_vids}, updated_at = {p_ts} WHERE id = {p_id}"
                        ),
                        &self.db,
                    )
                    .await?;
                }
            }
        }
        Ok(())
    }
}

#[async_trait]
impl VideoWatchRepository for SqlxVideoWatchRepository {
    async fn query_progress(&self, scope: ProgressScope) -> DomainResult<Vec<WatchProgress>> {
        match scope {
            ProgressScope::One { user_id, video_id } => Ok(self
                .get_progress_impl(user_id, video_id)
                .await?
                .into_iter()
                .collect()),
            ProgressScope::User(user_id) => self.list_user_progress_impl(user_id).await,
        }
    }

    async fn list_favorites(
        &self,
        user_id: UserId,
        kind: Option<VideoFavoriteKind>,
    ) -> DomainResult<Vec<VideoFavoriteEntry>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let sql = if let Some(k) = kind {
            let p_kind = b.bind_str(k.to_string());
            format!(
                "SELECT {FAVORITE_COLS} FROM video_favorites WHERE user_id = {p_uid} AND kind = {p_kind}"
            )
        } else {
            format!("SELECT {FAVORITE_COLS} FROM video_favorites WHERE user_id = {p_uid}")
        };
        let rows = b.exec_rows(sql, &self.db).await?;
        let mut out: Vec<VideoFavoriteEntry> = rows
            .iter()
            .map(Self::favorite_row_to_domain)
            .collect::<DomainResult<_>>()?;
        out.sort_by_key(|e| std::cmp::Reverse(e.created_at));
        Ok(out)
    }

    async fn query_shelves(&self, scope: VideoShelfScope) -> DomainResult<Vec<VideoShelf>> {
        match scope {
            VideoShelfScope::Id(id) => {
                let mut b = SqlBuilder::new(&self.db);
                let p_id = b.bind_uuid(id.0);
                let row = b
                    .exec_optional_row(
                        format!("SELECT {SHELF_COLS} FROM video_shelves WHERE id = {p_id} LIMIT 1"),
                        &self.db,
                    )
                    .await?;
                Ok(row
                    .as_ref()
                    .map(Self::shelf_row_to_domain)
                    .transpose()?
                    .into_iter()
                    .collect())
            }
            VideoShelfScope::User(user_id) => {
                let mut b = SqlBuilder::new(&self.db);
                let p_uid = b.bind_uuid(user_id.0);
                let rows = b
                    .exec_rows(
                        format!("SELECT {SHELF_COLS} FROM video_shelves WHERE user_id = {p_uid}"),
                        &self.db,
                    )
                    .await?;
                let mut out: Vec<VideoShelf> = rows
                    .iter()
                    .map(Self::shelf_row_to_domain)
                    .collect::<DomainResult<_>>()?;
                out.sort_by_key(|s| std::cmp::Reverse(s.updated_at));
                Ok(out)
            }
        }
    }

    async fn save(&self, mutation: VideoWatchMutation<'_>) -> DomainResult<()> {
        match mutation {
            VideoWatchMutation::Progress(p) => self.save_progress_impl(p).await,
            VideoWatchMutation::SetFavorite {
                user_id,
                kind,
                target_id,
            } => self.set_favorite_impl(user_id, kind, target_id).await,
            VideoWatchMutation::UnsetFavorite {
                user_id,
                kind,
                target_id,
            } => self.unset_favorite_impl(user_id, kind, target_id).await,
            VideoWatchMutation::Shelf(s) => self.save_shelf_impl(s).await,
        }
    }

    async fn purge(&self, scope: VideoWatchPurge<'_>) -> DomainResult<()> {
        match scope {
            VideoWatchPurge::VideoProgress(video_id) => {
                let mut b = SqlBuilder::new(&self.db);
                let p_vid = b.bind_uuid(video_id.0);
                b.exec_stmt(
                    format!("DELETE FROM video_watch_progress WHERE video_id = {p_vid}"),
                    &self.db,
                )
                .await
            }
            VideoWatchPurge::VideoReferences {
                video_id,
                deleted_show_id,
            } => {
                self.delete_video_references_impl(video_id, deleted_show_id)
                    .await
            }
            VideoWatchPurge::LibraryReferences {
                video_ids,
                show_ids,
            } => {
                self.delete_library_references_impl(video_ids, show_ids)
                    .await
            }
            VideoWatchPurge::Shelf(id) => {
                let mut b = SqlBuilder::new(&self.db);
                let p_id = b.bind_uuid(id.0);
                b.exec_stmt(
                    format!("DELETE FROM video_shelves WHERE id = {p_id}"),
                    &self.db,
                )
                .await
            }
            VideoWatchPurge::User(user_id) => {
                for table in ["video_watch_progress", "video_favorites", "video_shelves"] {
                    let mut b = SqlBuilder::new(&self.db);
                    let p_uid = b.bind_uuid(user_id.0);
                    b.exec_stmt(
                        format!("DELETE FROM {table} WHERE user_id = {p_uid}"),
                        &self.db,
                    )
                    .await?;
                }
                Ok(())
            }
            VideoWatchPurge::UserTargets {
                user_id,
                video_ids,
                show_id,
            } => {
                self.delete_by_user_and_targets_impl(user_id, video_ids, show_id)
                    .await
            }
        }
    }
}
