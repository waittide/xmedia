use std::collections::HashMap;

use async_trait::async_trait;
use uuid::Uuid;
use xmedia_core::domain::error::DomainResult;
use xmedia_core::domain::library::LibraryId;
use xmedia_core::infra::persistence::sql::{
    SqlBuilder, row_fields, val_i64, val_opt_string, val_uuid,
};

use crate::domain::id::ShowId;
use crate::domain::repository::{
    ShowScope, VideoCatalogDelete, VideoCatalogMutation, VideoCatalogRepository, VideoScope,
};
use crate::domain::video::{ShowQueryFilter, ShowSource, VideoItem, VideoShow};

use super::super::models::VideoShowModel;
use super::{ToastyVideoCatalogRepository, db_err};

impl ToastyVideoCatalogRepository {
    pub(super) fn show_to_domain(m: VideoShowModel) -> VideoShow {
        let source = if m.source_kind == "online_tracked"
            && let (Some(source_id), Some(item_id)) = (m.online_source_id, m.online_item_id)
            && !item_id.trim().is_empty()
        {
            ShowSource::OnlineTracked {
                source_id,
                item_id,
                detail_url: m.online_detail_url,
            }
        } else {
            ShowSource::Local
        };
        VideoShow {
            id: ShowId(m.id),
            library_id: LibraryId(m.library_id),
            show_key: m.show_key,
            source,
            title: m.title,
            original_title: m.original_title,
            summary: m.summary,
            year: m.year.and_then(|y| i32::try_from(y).ok()),
            rating: m.rating,
            studio: m.studio,
            premiered: m.premiered,
            content_rating: m.content_rating,
            genres: m.genres.0,
            tags: m.tags.0,
            poster_key: m.poster_key,
            season_count: u32::try_from(m.season_count.max(0)).unwrap_or(0),
            episode_count: u32::try_from(m.episode_count.max(0)).unwrap_or(0),
            created_at: m.created_at,
            updated_at: m.updated_at,
        }
    }

    async fn find_show_by_id_impl(&self, id: ShowId) -> DomainResult<Option<VideoShow>> {
        let mut db = self.db.clone();
        let row = VideoShowModel::filter_by_id(id.0)
            .first()
            .exec(&mut db)
            .await
            .map_err(db_err)?;
        Ok(row.map(Self::show_to_domain))
    }

    async fn find_show_by_key_impl(&self, show_key: &str) -> DomainResult<Option<VideoShow>> {
        let mut db = self.db.clone();
        let row = VideoShowModel::filter_by_show_key(show_key)
            .first()
            .exec(&mut db)
            .await
            .map_err(db_err)?;
        Ok(row.map(Self::show_to_domain))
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
        let mut db = self.db.clone();
        let rows = VideoShowModel::filter_by_online_source_id(source_id)
            .exec(&mut db)
            .await
            .map_err(db_err)?;
        Ok(rows.into_iter().map(Self::show_to_domain).find(|s| {
            matches!(
                &s.source,
                ShowSource::OnlineTracked {
                    source_id: sid,
                    item_id: iid,
                    ..
                } if *sid == source_id && iid == clean_item
            )
        }))
    }

    async fn find_shows_by_poster_key_impl(
        &self,
        poster_key: &str,
    ) -> DomainResult<Vec<VideoShow>> {
        let clean = poster_key.trim();
        if clean.is_empty() {
            return Ok(Vec::new());
        }
        let mut db = self.db.clone();
        let rows = VideoShowModel::filter_by_poster_key(clean.to_string())
            .exec(&mut db)
            .await
            .map_err(db_err)?;
        Ok(rows.into_iter().map(Self::show_to_domain).collect())
    }

    async fn list_shows_impl(&self, filter: &ShowQueryFilter) -> DomainResult<Vec<VideoShow>> {
        let mut db = self.db.clone();
        let rows = if let Some(lib_id) = filter.library_id {
            VideoShowModel::filter_by_library_id(lib_id.0)
                .exec(&mut db)
                .await
                .map_err(db_err)?
        } else {
            VideoShowModel::all().exec(&mut db).await.map_err(db_err)?
        };
        Ok(filter.apply(rows.into_iter().map(Self::show_to_domain)))
    }

    async fn save_show_impl(&self, s: &VideoShow) -> DomainResult<()> {
        let mut db = self.db.clone();
        let existing = VideoShowModel::filter_by_id(s.id.0)
            .first()
            .exec(&mut db)
            .await
            .map_err(db_err)?;
        let year_i64 = s.year.map(i64::from);
        let seasons_i64 = i64::from(s.season_count);
        let eps_i64 = i64::from(s.episode_count);
        let (source_kind, online_source_id, online_item_id, online_detail_url) = match &s.source {
            ShowSource::Local => ("local".to_string(), None, None, None),
            ShowSource::OnlineTracked {
                source_id,
                item_id,
                detail_url,
            } => (
                "online_tracked".to_string(),
                Some(*source_id),
                Some(item_id.clone()),
                detail_url.clone(),
            ),
        };

        if let Some(mut rec) = existing {
            rec.update()
                .library_id(s.library_id.0)
                .show_key(&s.show_key)
                .source_kind(source_kind)
                .online_source_id(online_source_id)
                .online_item_id(online_item_id)
                .online_detail_url(online_detail_url)
                .title(&s.title)
                .original_title(s.original_title.clone())
                .summary(&s.summary)
                .year(year_i64)
                .rating(s.rating)
                .studio(s.studio.clone())
                .premiered(s.premiered.clone())
                .content_rating(s.content_rating.clone())
                .genres(toasty::Json(s.genres.clone()))
                .tags(toasty::Json(s.tags.clone()))
                .poster_key(s.poster_key.clone())
                .season_count(seasons_i64)
                .episode_count(eps_i64)
                .updated_at(s.updated_at)
                .exec(&mut db)
                .await
                .map_err(db_err)?;
        } else {
            toasty::create!(VideoShowModel {
                id: s.id.0,
                library_id: s.library_id.0,
                show_key: s.show_key.clone(),
                source_kind,
                online_source_id,
                online_item_id,
                online_detail_url,
                title: s.title.clone(),
                original_title: s.original_title.clone(),
                summary: s.summary.clone(),
                year: year_i64,
                rating: s.rating,
                studio: s.studio.clone(),
                premiered: s.premiered.clone(),
                content_rating: s.content_rating.clone(),
                genres: toasty::Json(s.genres.clone()),
                tags: toasty::Json(s.tags.clone()),
                poster_key: s.poster_key.clone(),
                season_count: seasons_i64,
                episode_count: eps_i64,
                created_at: s.created_at,
                updated_at: s.updated_at,
            })
            .exec(&mut db)
            .await
            .map_err(db_err)?;
        }
        Ok(())
    }

    async fn delete_show_impl(&self, id: ShowId) -> DomainResult<()> {
        let mut db = self.db.clone();
        VideoShowModel::filter_by_id(id.0)
            .delete()
            .exec(&mut db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn recompute_show_aggregates_impl(&self) -> DomainResult<()> {
        let mut db = self.db.clone();

        // Single SQL aggregation over video_items avoids loading and deserializing every
        // VideoItemModel (including audio/subtitle stream JSON) into Rust memory.
        struct ShowAgg {
            total_refs: i64,
            ep_count: i64,
            season_count: i64,
            fallback_poster: Option<String>,
        }
        let mut agg_b = SqlBuilder::new(&db);
        let not_missing_expr = agg_b.not_missing("is_missing");
        let agg_sql = format!(
            "SELECT show_id, \
                    COUNT(*) AS total_refs, \
                    SUM(CASE WHEN {not_missing_expr} THEN 1 ELSE 0 END) AS ep_count, \
                    COUNT(DISTINCT CASE WHEN {not_missing_expr} THEN COALESCE(season_number, 1) END) AS season_count, \
                    MIN(CASE WHEN {not_missing_expr} AND poster_key IS NOT NULL THEN poster_key END) AS fallback_poster \
             FROM video_items \
             WHERE show_id IS NOT NULL \
             GROUP BY show_id"
        );
        let agg_rows = agg_b.exec_rows(agg_sql, &mut db).await?;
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
        let show_rows = SqlBuilder::new(&db)
            .exec_rows(
                "SELECT id, episode_count, season_count, poster_key FROM video_shows".to_string(),
                &mut db,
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
                let mut ub = SqlBuilder::new(&db);
                let p_ep = ub.bind_val(agg.ep_count);
                let p_sc = ub.bind_val(agg.season_count);
                let p_pk = match next_poster {
                    Some(pk) => ub.bind_val(pk),
                    None => "NULL".to_string(),
                };
                let p_id = ub.bind_uuid(show_id);
                let update_sql = format!(
                    "UPDATE video_shows SET episode_count = {p_ep}, season_count = {p_sc}, poster_key = {p_pk} WHERE id = {p_id}"
                );
                ub.exec_stmt(update_sql, &mut db).await?;
            }
        }

        if !orphan_ids.is_empty() {
            for chunk in orphan_ids.chunks(200) {
                let mut fb = SqlBuilder::new(&db);
                let p_kind = fb.bind_val("show".to_string());
                let in_targets = fb.bind_uuid_set("target_id", chunk.iter().copied(), chunk.len());
                fb.exec_stmt(
                    format!("DELETE FROM video_favorites WHERE kind = {p_kind} AND {in_targets}"),
                    &mut db,
                )
                .await?;

                let mut sb = SqlBuilder::new(&db);
                let in_shows = sb.bind_uuid_set("id", chunk.iter().copied(), chunk.len());
                sb.exec_stmt(format!("DELETE FROM video_shows WHERE {in_shows}"), &mut db)
                    .await?;
            }
        }
        Ok(())
    }
}

#[async_trait]
impl VideoCatalogRepository for ToastyVideoCatalogRepository {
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
