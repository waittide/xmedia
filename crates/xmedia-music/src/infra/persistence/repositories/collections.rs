mod engagement;

use std::collections::HashSet;

use async_trait::async_trait;
use jiff::Timestamp;
use uuid::Uuid;
use xmedia_core::Db;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::user::UserId;
use xmedia_core::infra::persistence::sql::{
    SqlBuilder, SqlValue, prune_json_uuid_shelf_column, row_fields, val_bool, val_i64, val_json,
    val_opt_string, val_opt_uuid, val_string, val_timestamp, val_uuid,
};

use crate::domain::catalog::{AlbumId, ArtistId, TrackId};
use crate::domain::collection::{
    AudioBookmark, PlayQueue, Playlist, PlaylistId, ScrobbleEntry, StarTargetKind,
    UserEngagementSnapshot,
};
use crate::domain::repository::{
    CollectionMutation, CollectionPurgeScope, MusicCollectionRepository, PlaylistQuery,
};

const PLAYLIST_SELECT_COLUMNS: &str = "id, owner_id, owner_username, name, comment, is_public, \
    track_ids, created_at, updated_at";

#[derive(Clone)]
pub struct SqlxMusicCollectionRepository {
    pub(super) db: Db,
}

impl SqlxMusicCollectionRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    fn row_to_playlist(row: &SqlValue) -> DomainResult<Playlist> {
        let f = row_fields(row)?;
        if f.len() < 9 {
            return Err(DomainError::Persistence(format!(
                "expected 9 music_playlists columns, got {}",
                f.len()
            )));
        }
        Ok(Playlist {
            id: PlaylistId(val_uuid(&f[0])?),
            owner_id: UserId(val_uuid(&f[1])?),
            owner_username: val_string(&f[2])?,
            name: val_string(&f[3])?,
            comment: val_opt_string(&f[4])?,
            is_public: val_bool(&f[5])?,
            track_ids: val_json(&f[6])?,
            created_at: val_timestamp(&f[7])?,
            updated_at: val_timestamp(&f[8])?,
        })
    }

    async fn find_playlist_by_id_impl(&self, id: PlaylistId) -> DomainResult<Option<Playlist>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id.0);
        let sql = format!(
            "SELECT {PLAYLIST_SELECT_COLUMNS} FROM music_playlists WHERE id = {p_id} LIMIT 1"
        );
        let row = b.exec_optional_row(sql, &self.db).await?;
        row.as_ref().map(Self::row_to_playlist).transpose()
    }

    async fn list_visible_playlists_impl(&self, user_id: UserId) -> DomainResult<Vec<Playlist>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let p_pub = b.bind_bool(true);
        let sql = format!(
            "SELECT {PLAYLIST_SELECT_COLUMNS} FROM music_playlists \
             WHERE owner_id = {p_uid} OR is_public = {p_pub} ORDER BY updated_at DESC"
        );
        let rows = b.exec_rows(sql, &self.db).await?;
        rows.iter().map(Self::row_to_playlist).collect()
    }

    async fn save_playlist_impl(&self, playlist: &Playlist) -> DomainResult<()> {
        let mut probe = SqlBuilder::new(&self.db);
        let p_probe = probe.bind_uuid(playlist.id.0);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM music_playlists WHERE id = {p_probe} LIMIT 1"),
                &self.db,
            )
            .await?
            .is_some();

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_owner_name = b.bind_str(&playlist.owner_username);
            let p_name = b.bind_str(&playlist.name);
            let p_comment = b.bind_opt_str(playlist.comment.as_deref());
            let p_pub = b.bind_bool(playlist.is_public);
            let p_tracks = b.bind_json(&playlist.track_ids)?;
            let p_upd = b.bind_timestamp(playlist.updated_at);
            let p_id = b.bind_uuid(playlist.id.0);
            let sql = format!(
                "UPDATE music_playlists SET owner_username = {p_owner_name}, name = {p_name}, \
                 comment = {p_comment}, is_public = {p_pub}, track_ids = {p_tracks}, \
                 updated_at = {p_upd} WHERE id = {p_id}"
            );
            b.exec_stmt(sql, &self.db).await?;
        } else {
            let p_id = b.bind_uuid(playlist.id.0);
            let p_owner = b.bind_uuid(playlist.owner_id.0);
            let p_owner_name = b.bind_str(&playlist.owner_username);
            let p_name = b.bind_str(&playlist.name);
            let p_comment = b.bind_opt_str(playlist.comment.as_deref());
            let p_pub = b.bind_bool(playlist.is_public);
            let p_tracks = b.bind_json(&playlist.track_ids)?;
            let p_cre = b.bind_timestamp(playlist.created_at);
            let p_upd = b.bind_timestamp(playlist.updated_at);
            let sql = format!(
                "INSERT INTO music_playlists \
                 (id, owner_id, owner_username, name, comment, is_public, track_ids, \
                  created_at, updated_at) \
                 VALUES ({p_id}, {p_owner}, {p_owner_name}, {p_name}, {p_comment}, {p_pub}, \
                         {p_tracks}, {p_cre}, {p_upd})"
            );
            b.exec_stmt(sql, &self.db).await?;
        }
        Ok(())
    }

    async fn delete_playlist_impl(&self, id: PlaylistId) -> DomainResult<()> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id.0);
        b.exec_stmt(
            format!("DELETE FROM music_playlists WHERE id = {p_id}"),
            &self.db,
        )
        .await
    }

    async fn delete_tracks_references_impl(
        &self,
        track_ids: &[TrackId],
        deleted_album_ids: &[AlbumId],
        deleted_artist_ids: &[ArtistId],
    ) -> DomainResult<()> {
        if track_ids.is_empty() && deleted_album_ids.is_empty() && deleted_artist_ids.is_empty() {
            return Ok(());
        }

        let track_id_set: HashSet<TrackId> = track_ids.iter().copied().collect();
        let raw_track_ids: Vec<Uuid> = track_ids.iter().map(|id| id.0).collect();

        if !track_id_set.is_empty() {
            prune_json_uuid_shelf_column(&self.db, "music_playlists", "track_ids", &raw_track_ids)
                .await?;

            let queue_rows = SqlBuilder::new(&self.db)
                .exec_rows(
                    "SELECT user_id, track_ids, current_track_id, position_ms FROM music_play_queues"
                        .to_string(),
                    &self.db,
                )
                .await?;
            let now = Timestamp::now();
            for row in &queue_rows {
                let f = row_fields(row)?;
                if f.len() < 4 {
                    continue;
                }
                let q_user_id = val_uuid(&f[0])?;
                let q_track_ids: Vec<TrackId> = val_json(&f[1])?;
                let q_current = val_opt_uuid(&f[2])?;
                let q_pos = val_i64(&f[3])?;
                let has_in_list = q_track_ids.iter().any(|id| track_id_set.contains(id));
                let is_current = q_current.is_some_and(|cid| track_id_set.contains(&TrackId(cid)));
                if has_in_list || is_current {
                    let filtered: Vec<TrackId> = q_track_ids
                        .into_iter()
                        .filter(|id| !track_id_set.contains(id))
                        .collect();
                    let next_current = if is_current {
                        filtered.first().map(|id| id.0)
                    } else {
                        q_current
                    };
                    let next_position = if is_current { 0 } else { q_pos };
                    let mut ub = SqlBuilder::new(&self.db);
                    let p_tracks = ub.bind_json(&filtered)?;
                    let p_cur = ub.bind_opt_uuid(next_current);
                    let p_pos = ub.bind_i64(next_position);
                    let p_upd = ub.bind_timestamp(now);
                    let p_uid = ub.bind_uuid(q_user_id);
                    let sql = format!(
                        "UPDATE music_play_queues SET track_ids = {p_tracks}, \
                         current_track_id = {p_cur}, position_ms = {p_pos}, updated_at = {p_upd} \
                         WHERE user_id = {p_uid}"
                    );
                    ub.exec_stmt(sql, &self.db).await?;
                }
            }

            for chunk in raw_track_ids.chunks(500) {
                for table in ["music_bookmarks", "music_play_stats", "music_scrobbles"] {
                    let mut b = SqlBuilder::new(&self.db);
                    let cond = b.bind_uuid_set("track_id", chunk.iter().copied(), chunk.len());
                    b.exec_stmt(format!("DELETE FROM {table} WHERE {cond}"), &self.db)
                        .await?;
                }
            }
        }

        let raw_album_ids: Vec<Uuid> = deleted_album_ids.iter().map(|id| id.0).collect();
        if !raw_album_ids.is_empty() {
            for chunk in raw_album_ids.chunks(500) {
                let mut b = SqlBuilder::new(&self.db);
                let cond = b.bind_uuid_set("album_id", chunk.iter().copied(), chunk.len());
                b.exec_stmt(
                    format!("DELETE FROM music_play_stats WHERE {cond}"),
                    &self.db,
                )
                .await?;
            }
        }

        let raw_artist_ids: Vec<Uuid> = deleted_artist_ids.iter().map(|id| id.0).collect();
        for (kind, ids) in [
            (StarTargetKind::Track, raw_track_ids.as_slice()),
            (StarTargetKind::Album, raw_album_ids.as_slice()),
            (StarTargetKind::Artist, raw_artist_ids.as_slice()),
        ] {
            if ids.is_empty() {
                continue;
            }
            let kind_str = kind.to_string();
            for chunk in ids.chunks(500) {
                for table in ["music_starred_items", "music_ratings"] {
                    let mut b = SqlBuilder::new(&self.db);
                    let p_kind = b.bind_str(&kind_str);
                    let cond = b.bind_uuid_set("target_id", chunk.iter().copied(), chunk.len());
                    b.exec_stmt(
                        format!("DELETE FROM {table} WHERE kind = {p_kind} AND {cond}"),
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
impl MusicCollectionRepository for SqlxMusicCollectionRepository {
    async fn query_playlists(&self, scope: PlaylistQuery) -> DomainResult<Vec<Playlist>> {
        match scope {
            PlaylistQuery::Id(id) => Ok(self
                .find_playlist_by_id_impl(id)
                .await?
                .into_iter()
                .collect()),
            PlaylistQuery::VisibleTo(user_id) => self.list_visible_playlists_impl(user_id).await,
        }
    }

    async fn get_play_queue(&self, user_id: UserId) -> DomainResult<Option<PlayQueue>> {
        self.get_play_queue_impl(user_id).await
    }

    async fn query_bookmarks(
        &self,
        user_id: UserId,
        track_id: Option<TrackId>,
    ) -> DomainResult<Vec<AudioBookmark>> {
        match track_id {
            Some(tid) => Ok(self
                .get_bookmark_impl(user_id, tid)
                .await?
                .into_iter()
                .collect()),
            None => self.list_bookmarks_impl(user_id).await,
        }
    }

    async fn load_engagement(
        &self,
        user_id: UserId,
        kind: Option<StarTargetKind>,
    ) -> DomainResult<UserEngagementSnapshot> {
        let starred = self.list_starred_impl(user_id, kind).await?;
        let ratings = self.list_user_ratings_impl(user_id).await?;
        let play_stats = self.list_user_play_stats_impl(user_id).await?;
        Ok(UserEngagementSnapshot {
            starred,
            ratings,
            play_stats,
        })
    }

    async fn list_recent_scrobbles(
        &self,
        user_id: UserId,
        limit: u32,
    ) -> DomainResult<Vec<ScrobbleEntry>> {
        self.list_recent_scrobbles_impl(user_id, limit).await
    }

    async fn save(&self, mutation: CollectionMutation<'_>) -> DomainResult<()> {
        match mutation {
            CollectionMutation::Playlist(playlist) => self.save_playlist_impl(playlist).await,
            CollectionMutation::PlayQueue(queue) => self.save_play_queue_impl(queue).await,
            CollectionMutation::Bookmark(bookmark) => self.save_bookmark_impl(bookmark).await,
            CollectionMutation::Star {
                user_id,
                kind,
                target_id,
                starred_at,
            } => match starred_at {
                Some(ts) => self.set_starred_impl(user_id, kind, target_id, ts).await,
                None => self.unset_starred_impl(user_id, kind, target_id).await,
            },
            CollectionMutation::Rating {
                user_id,
                kind,
                target_id,
                rating,
            } => match rating {
                Some(val) => self.set_rating_impl(user_id, kind, target_id, val).await,
                None => self.remove_rating_impl(user_id, kind, target_id).await,
            },
            CollectionMutation::Scrobble {
                user_id,
                track_id,
                album_id,
                played_at,
            } => {
                let _ = self
                    .record_play_impl(user_id, track_id, album_id, played_at)
                    .await?;
                Ok(())
            }
            CollectionMutation::PlayStat(stat) => self.upsert_play_stat_impl(stat).await,
        }
    }

    async fn purge(&self, scope: CollectionPurgeScope<'_>) -> DomainResult<()> {
        match scope {
            CollectionPurgeScope::Playlist(id) => self.delete_playlist_impl(id).await,
            CollectionPurgeScope::Bookmark { user_id, track_id } => {
                self.delete_bookmark_impl(user_id, track_id).await
            }
            CollectionPurgeScope::User(user_id) => self.delete_by_user_impl(user_id).await,
            CollectionPurgeScope::UserTrack { user_id, track_id } => {
                self.delete_by_user_and_track_impl(user_id, track_id).await
            }
            CollectionPurgeScope::DeletedCatalog {
                track_ids,
                album_ids,
                artist_ids,
            } => {
                self.delete_tracks_references_impl(track_ids, album_ids, artist_ids)
                    .await
            }
        }
    }
}
