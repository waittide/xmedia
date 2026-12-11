use std::collections::HashMap;

use async_trait::async_trait;
use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::LibraryId;
use xmedia_core::infra::persistence::sql::{
    SqlBuilder, SqlValue, row_fields, val_i64, val_json, val_opt_f64, val_opt_i64, val_opt_string,
    val_opt_uuid, val_string, val_timestamp, val_uuid,
};

use crate::domain::id::ShowId;
use crate::domain::repository::{
    ShowScope, VideoCatalogDelete, VideoCatalogMutation, VideoCatalogRepository, VideoScope,
};
use crate::domain::video::{ShowQueryFilter, ShowSource, VideoItem, VideoShow};

use super::SqlxVideoCatalogRepository;

const SHOW_COLS: &str = "id, library_id, show_key, source_kind, online_source_id, \
    online_item_id, online_detail_url, title, original_title, summary, year, rating, \
    studio, premiered, content_rating, genres, tags, poster_key, season_count, \
    episode_count, created_at, updated_at";

impl SqlxVideoCatalogRepository {
    pub(super) fn show_row_to_domain(row: &SqlValue) -> DomainResult<VideoShow> {
        let f = row_fields(row)?;
        if f.len() < 22 {
            return Err(DomainError::Persistence("short video_shows row".into()));
        }
        let source_kind = val_string(&f[3])?;
        let online_source_id = val_opt_uuid(&f[4])?;
        let online_item_id = val_opt_string(&f[5])?;
        let online_detail_url = val_opt_string(&f[6])?;
        let source = if source_kind == "online_tracked"
            && let (Some(source_id), Some(item_id)) = (online_source_id, online_item_id)
            && !item_id.trim().is_empty()
        {
            ShowSource::OnlineTracked {
                source_id,
                item_id,
                detail_url: online_detail_url,
            }
        } else {
            ShowSource::Local
        };
        Ok(VideoShow {
            id: ShowId(val_uuid(&f[0])?),
            library_id: LibraryId(val_uuid(&f[1])?),
            show_key: val_string(&f[2])?,
            source,
            title: val_string(&f[7])?,
            original_title: val_opt_string(&f[8])?,
            summary: val_string(&f[9])?,
            year: val_opt_i64(&f[10])?.and_then(|y| i32::try_from(y).ok()),
            rating: val_opt_f64(&f[11])?,
            studio: val_opt_string(&f[12])?,
            premiered: val_opt_string(&f[13])?,
            content_rating: val_opt_string(&f[14])?,
            genres: val_json(&f[15])?,
            tags: val_json(&f[16])?,
            poster_key: val_opt_string(&f[17])?,
            season_count: u32::try_from(val_i64(&f[18])?.max(0)).unwrap_or(0),
            episode_count: u32::try_from(val_i64(&f[19])?.max(0)).unwrap_or(0),
            created_at: val_timestamp(&f[20])?,
            updated_at: val_timestamp(&f[21])?,
        })
    }

    async fn find_show_by_id_impl(&self, id: ShowId) -> DomainResult<Option<VideoShow>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id.0);
        let row = b
            .exec_optional_row(
                format!("SELECT {SHOW_COLS} FROM video_shows WHERE id = {p_id} LIMIT 1"),
                &self.db,
            )
            .await?;
        row.as_ref().map(Self::show_row_to_domain).transpose()
    }

    async fn find_show_by_key_impl(&self, show_key: &str) -> DomainResult<Option<VideoShow>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_key = b.bind_str(show_key);
        let row = b
            .exec_optional_row(
                format!("SELECT {SHOW_COLS} FROM video_shows WHERE show_key = {p_key} LIMIT 1"),
                &self.db,
            )
            .await?;
        row.as_ref().map(Self::show_row_to_domain).transpose()
    }

    async fn find_online_tracked_show_impl(
        &self,
        source_id: Uuid,
        item_id: &str,
    ) -> DomainResult<Option<VideoShow>> {
        let clean_item = item_id.trim();
        if clean_item.is_empty() {
            return Ok(None);
        }
        let mut b = SqlBuilder::new(&self.db);
        let p_sid = b.bind_uuid(source_id);
        let p_iid = b.bind_str(clean_item);
        let p_kind = b.bind_str("online_tracked");
        let row = b
            .exec_optional_row(
                format!(
                    "SELECT {SHOW_COLS} FROM video_shows \
                     WHERE online_source_id = {p_sid} AND online_item_id = {p_iid} AND source_kind = {p_kind} \
                     LIMIT 1"
                ),
                &self.db,
            )
            .await?;
        row.as_ref().map(Self::show_row_to_domain).transpose()
    }

    async fn find_shows_by_poster_key_impl(
        &self,
        poster_key: &str,
    ) -> DomainResult<Vec<VideoShow>> {
        let clean = poster_key.trim();
        if clean.is_empty() {
            return Ok(Vec::new());
        }
        let mut b = SqlBuilder::new(&self.db);
        let p_key = b.bind_str(clean);
        let rows = b
            .exec_rows(
                format!("SELECT {SHOW_COLS} FROM video_shows WHERE poster_key = {p_key}"),
                &self.db,
            )
            .await?;
        rows.iter().map(Self::show_row_to_domain).collect()
    }

    async fn list_shows_impl(&self, filter: &ShowQueryFilter) -> DomainResult<Vec<VideoShow>> {
        let mut b = SqlBuilder::new(&self.db);
        let sql = if let Some(lib_id) = filter.library_id {
            let p_lib = b.bind_uuid(lib_id.0);
            format!("SELECT {SHOW_COLS} FROM video_shows WHERE library_id = {p_lib}")
        } else {
            format!("SELECT {SHOW_COLS} FROM video_shows")
        };
        let rows = b.exec_rows(sql, &self.db).await?;
        let shows: Vec<VideoShow> = rows
            .iter()
            .map(Self::show_row_to_domain)
            .collect::<DomainResult<_>>()?;
        Ok(filter.apply(shows))
    }

    async fn save_show_impl(&self, s: &VideoShow) -> DomainResult<()> {
        let mut probe = SqlBuilder::new(&self.db);
        let pid = probe.bind_uuid(s.id.0);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM video_shows WHERE id = {pid} LIMIT 1"),
                &self.db,
            )
            .await?
            .is_some();

        let year_i64 = s.year.map(i64::from);
        let seasons_i64 = i64::from(s.season_count);
        let eps_i64 = i64::from(s.episode_count);
        let (source_kind, online_source_id, online_item_id, online_detail_url) = match &s.source {
            ShowSource::Local => ("local", None, None, None),
            ShowSource::OnlineTracked {
                source_id,
                item_id,
                detail_url,
            } => (
                "online_tracked",
                Some(*source_id),
                Some(item_id.as_str()),
                detail_url.as_deref(),
            ),
        };

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_lib = b.bind_uuid(s.library_id.0);
            let p_key = b.bind_str(&s.show_key);
            let p_sk = b.bind_str(source_kind);
            let p_osid = b.bind_opt_uuid(online_source_id);
            let p_oiid = b.bind_opt_str(online_item_id);
            let p_odurl = b.bind_opt_str(online_detail_url);
            let p_title = b.bind_str(&s.title);
            let p_orig = b.bind_opt_str(s.original_title.as_deref());
            let p_summary = b.bind_str(&s.summary);
            let p_year = b.bind_opt_i64(year_i64);
            let p_rating = b.bind_opt_f64(s.rating);
            let p_studio = b.bind_opt_str(s.studio.as_deref());
            let p_prem = b.bind_opt_str(s.premiered.as_deref());
            let p_cr = b.bind_opt_str(s.content_rating.as_deref());
            let p_genres = b.bind_json(&s.genres)?;
            let p_tags = b.bind_json(&s.tags)?;
            let p_poster = b.bind_opt_str(s.poster_key.as_deref());
            let p_seasons = b.bind_i64(seasons_i64);
            let p_eps = b.bind_i64(eps_i64);
            let p_updated = b.bind_timestamp(s.updated_at);
            let p_id = b.bind_uuid(s.id.0);
            let sql = format!(
                "UPDATE video_shows SET \
                 library_id = {p_lib}, show_key = {p_key}, source_kind = {p_sk}, \
                 online_source_id = {p_osid}, online_item_id = {p_oiid}, online_detail_url = {p_odurl}, \
                 title = {p_title}, original_title = {p_orig}, summary = {p_summary}, \
                 year = {p_year}, rating = {p_rating}, studio = {p_studio}, \
                 premiered = {p_prem}, content_rating = {p_cr}, genres = {p_genres}, \
                 tags = {p_tags}, poster_key = {p_poster}, season_count = {p_seasons}, \
                 episode_count = {p_eps}, updated_at = {p_updated} \
                 WHERE id = {p_id}"
            );
            b.exec_stmt(sql, &self.db).await?;
        } else {
            let p_id = b.bind_uuid(s.id.0);
            let p_lib = b.bind_uuid(s.library_id.0);
            let p_key = b.bind_str(&s.show_key);
            let p_sk = b.bind_str(source_kind);
            let p_osid = b.bind_opt_uuid(online_source_id);
            let p_oiid = b.bind_opt_str(online_item_id);
            let p_odurl = b.bind_opt_str(online_detail_url);
            let p_title = b.bind_str(&s.title);
            let p_orig = b.bind_opt_str(s.original_title.as_deref());
            let p_summary = b.bind_str(&s.summary);
            let p_year = b.bind_opt_i64(year_i64);
            let p_rating = b.bind_opt_f64(s.rating);
            let p_studio = b.bind_opt_str(s.studio.as_deref());
            let p_prem = b.bind_opt_str(s.premiered.as_deref());
            let p_cr = b.bind_opt_str(s.content_rating.as_deref());
            let p_genres = b.bind_json(&s.genres)?;
            let p_tags = b.bind_json(&s.tags)?;
            let p_poster = b.bind_opt_str(s.poster_key.as_deref());
            let p_seasons = b.bind_i64(seasons_i64);
            let p_eps = b.bind_i64(eps_i64);
            let p_created = b.bind_timestamp(s.created_at);
            let p_updated = b.bind_timestamp(s.updated_at);
            let sql = format!(
                "INSERT INTO video_shows ({SHOW_COLS}) VALUES (\
                 {p_id}, {p_lib}, {p_key}, {p_sk}, {p_osid}, {p_oiid}, {p_odurl}, \
                 {p_title}, {p_orig}, {p_summary}, {p_year}, {p_rating}, {p_studio}, \
                 {p_prem}, {p_cr}, {p_genres}, {p_tags}, {p_poster}, {p_seasons}, \
                 {p_eps}, {p_created}, {p_updated})"
            );
            b.exec_stmt(sql, &self.db).await?;
        }
        Ok(())
    }

    async fn delete_show_impl(&self, id: ShowId) -> DomainResult<()> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id.0);
        b.exec_stmt(
            format!("DELETE FROM video_shows WHERE id = {p_id}"),
            &self.db,
        )
        .await
    }

    async fn recompute_show_aggregates_impl(&self) -> DomainResult<()> {
        // Single SQL aggregation over video_items avoids loading and deserializing every
        // video row (including audio/subtitle stream JSON) into Rust memory.
        struct ShowAgg {
            total_refs: i64,
            ep_count: i64,
            season_count: i64,
            fallback_poster: Option<String>,
        }
        let mut agg_b = SqlBuilder::new(&self.db);
        let nm1 = agg_b.not_missing("is_missing");
        let nm2 = agg_b.not_missing("is_missing");
        let nm3 = agg_b.not_missing("is_missing");
        let agg_sql = format!(
            "SELECT show_id, \
                    COUNT(*) AS total_refs, \
                    COUNT(CASE WHEN {nm1} THEN 1 END) AS ep_count, \
                    COUNT(DISTINCT CASE WHEN {nm2} THEN COALESCE(season_number, 1) END) AS season_count, \
                    MIN(CASE WHEN {nm3} AND poster_key IS NOT NULL THEN poster_key END) AS fallback_poster \
             FROM video_items \
             WHERE show_id IS NOT NULL \
             GROUP BY show_id"
        );
        let agg_rows = agg_b.exec_rows(agg_sql, &self.db).await?;
        let mut stats_by_show: HashMap<Uuid, ShowAgg> = HashMap::with_capacity(agg_rows.len());
        for row in agg_rows {
            let f = row_fields(&row)?;
            if f.len() < 5 {
                continue;
            }
            let sid = val_uuid(&f[0])?;
            stats_by_show.insert(
                sid,
                ShowAgg {
                    total_refs: val_i64(&f[1])?,
                    ep_count: val_i64(&f[2])?,
                    season_count: val_i64(&f[3])?,
                    fallback_poster: val_opt_string(&f[4])?,
                },
            );
        }

        // Fetch only the 4 lightweight columns needed from video_shows (skipping summary/genres/tags).
        let show_rows = SqlBuilder::new(&self.db)
            .exec_rows(
                "SELECT id, episode_count, season_count, poster_key FROM video_shows".to_string(),
                &self.db,
            )
            .await?;

        let mut orphan_ids: Vec<Uuid> = Vec::new();
        for row in show_rows {
            let f = row_fields(&row)?;
            if f.len() < 4 {
                continue;
            }
            let show_id = val_uuid(&f[0])?;
            let cur_ep = val_i64(&f[1])?;
            let cur_season = val_i64(&f[2])?;
            let cur_poster = val_opt_string(&f[3])?;

            let Some(agg) = stats_by_show.get(&show_id).filter(|a| a.total_refs > 0) else {
                orphan_ids.push(show_id);
                continue;
            };

            let next_poster = cur_poster.clone().or_else(|| agg.fallback_poster.clone());
            if cur_ep != agg.ep_count || cur_season != agg.season_count || cur_poster != next_poster
            {
                let mut ub = SqlBuilder::new(&self.db);
                let p_ep = ub.bind_i64(agg.ep_count);
                let p_sc = ub.bind_i64(agg.season_count);
                let p_pk = ub.bind_opt_str(next_poster.as_deref());
                let p_id = ub.bind_uuid(show_id);
                let update_sql = format!(
                    "UPDATE video_shows SET episode_count = {p_ep}, season_count = {p_sc}, poster_key = {p_pk} WHERE id = {p_id}"
                );
                ub.exec_stmt(update_sql, &self.db).await?;
            }
        }

        if !orphan_ids.is_empty() {
            for chunk in orphan_ids.chunks(200) {
                let mut fb = SqlBuilder::new(&self.db);
                let p_kind = fb.bind_str("show");
                let in_targets = fb.bind_uuid_set("target_id", chunk.iter().copied(), chunk.len());
                fb.exec_stmt(
                    format!("DELETE FROM video_favorites WHERE kind = {p_kind} AND {in_targets}"),
                    &self.db,
                )
                .await?;

                let mut sb = SqlBuilder::new(&self.db);
                let in_shows = sb.bind_uuid_set("id", chunk.iter().copied(), chunk.len());
                sb.exec_stmt(
                    format!("DELETE FROM video_shows WHERE {in_shows}"),
                    &self.db,
                )
                .await?;
            }
        }
        Ok(())
    }
}

#[async_trait]
impl VideoCatalogRepository for SqlxVideoCatalogRepository {
    async fn query_videos(&self, scope: VideoScope<'_>) -> DomainResult<Vec<VideoItem>> {
        match scope {
            VideoScope::Id(id) => Ok(self.find_video_by_id_impl(id).await?.into_iter().collect()),
            VideoScope::Ids(ids) => self.find_videos_by_ids_impl(ids).await,
            VideoScope::PosterKey(key) => self.find_videos_by_poster_key_impl(key).await,
            VideoScope::Library(lib_id) => self.list_videos_by_library_impl(lib_id).await,
            VideoScope::ShowEpisodes(show_id) => self.list_episodes_by_show_impl(show_id).await,
            VideoScope::Filter(filter) => self.list_videos_impl(filter).await,
        }
    }

    async fn query_shows(&self, scope: ShowScope<'_>) -> DomainResult<Vec<VideoShow>> {
        match scope {
            ShowScope::Id(id) => Ok(self.find_show_by_id_impl(id).await?.into_iter().collect()),
            ShowScope::Key(key) => Ok(self.find_show_by_key_impl(key).await?.into_iter().collect()),
            ShowScope::OnlineTracked { source_id, item_id } => Ok(self
                .find_online_tracked_show_impl(source_id, item_id)
                .await?
                .into_iter()
                .collect()),
            ShowScope::PosterKey(key) => self.find_shows_by_poster_key_impl(key).await,
            ShowScope::Filter(filter) => self.list_shows_impl(filter).await,
        }
    }

    async fn save(&self, mutation: VideoCatalogMutation<'_>) -> DomainResult<()> {
        match mutation {
            VideoCatalogMutation::Video(v) => self.save_video_impl(v).await,
            VideoCatalogMutation::Show(s) => self.save_show_impl(s).await,
            VideoCatalogMutation::RecomputeShowAggregates => {
                self.recompute_show_aggregates_impl().await
            }
        }
    }

    async fn delete(&self, scope: VideoCatalogDelete) -> DomainResult<()> {
        match scope {
            VideoCatalogDelete::Video(id) => self.delete_video_impl(id).await,
            VideoCatalogDelete::LibraryVideos(lib_id) => {
                self.delete_videos_by_library_impl(lib_id).await
            }
            VideoCatalogDelete::Show(id) => self.delete_show_impl(id).await,
        }
    }
}
