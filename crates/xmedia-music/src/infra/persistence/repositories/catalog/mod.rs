mod albums_artists;
mod bound_albums_artists;
mod bound_catalog;
mod sql;
mod tags_search;
mod tracks;

use std::collections::HashSet;

use async_trait::async_trait;
use xmedia_core::Db;
use xmedia_core::domain::error::DomainResult;

use crate::domain::catalog::{
    Album, AlbumId, Artist, ArtistId, PagedResult, Track, TrackId, TrackQuery,
};
use crate::domain::collection::StarTargetKind;
use crate::domain::repository::{
    AlbumScope, ArtistScope, CatalogFacetQuery, CatalogFacetResult, CatalogMutation,
    MusicCatalogRepository, TrackDeleteScope, TrackScope,
};

#[derive(Clone)]
pub struct SqlxMusicCatalogRepository {
    pub(super) db: Db,
}

impl SqlxMusicCatalogRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }
}

fn unpaged<T>(items: Vec<T>) -> PagedResult<T> {
    let total = items.len() as u64;
    let page_size = u32::try_from(items.len().max(1)).unwrap_or(u32::MAX);
    PagedResult {
        items,
        total,
        page: 1,
        page_size,
    }
}

#[async_trait]
impl MusicCatalogRepository for SqlxMusicCatalogRepository {
    async fn query_tracks(&self, scope: TrackScope<'_>) -> DomainResult<Vec<Track>> {
        match scope {
            TrackScope::Id(id) => Ok(self.find_track_by_id_impl(id).await?.into_iter().collect()),
            TrackScope::Ids(ids) => self.find_tracks_by_ids_impl(ids).await,
            TrackScope::CoverKey(key) => self.find_tracks_by_cover_key_impl(key).await,
            TrackScope::Library(lib_id) => self.list_tracks_by_library_impl(lib_id).await,
            TrackScope::Album { album_id, allowed } => match allowed {
                Some(set) => self.list_bound_tracks_by_album_impl(set, album_id).await,
                None => self.list_tracks_by_album_impl(album_id).await,
            },
            TrackScope::Artist { artist_id, allowed } => match allowed {
                Some(set) => self.list_bound_tracks_by_artist_impl(set, artist_id).await,
                None => self.list_tracks_by_artist_impl(artist_id).await,
            },
            TrackScope::Offset {
                allowed,
                query,
                offset,
                limit,
            } => {
                self.list_bound_tracks_offset_impl(allowed, query, offset, limit)
                    .await
            }
            TrackScope::Random {
                allowed,
                size,
                library_id,
                genre,
                from_year,
                to_year,
            } => {
                self.list_random_bound_tracks_impl(
                    allowed, size, library_id, genre, from_year, to_year,
                )
                .await
            }
        }
    }

    async fn search_tracks(
        &self,
        allowed: Option<&HashSet<TrackId>>,
        query: &TrackQuery,
    ) -> DomainResult<PagedResult<Track>> {
        match allowed {
            Some(set) => self.query_bound_tracks_impl(set, query).await,
            None => self.query_tracks_impl(query).await,
        }
    }

    async fn query_albums(&self, scope: AlbumScope<'_>) -> DomainResult<PagedResult<Album>> {
        match scope {
            AlbumScope::Id(id) => Ok(unpaged(
                self.find_album_by_id_impl(id).await?.into_iter().collect(),
            )),
            AlbumScope::Key(key) => Ok(unpaged(
                self.find_album_by_key_impl(key)
                    .await?
                    .into_iter()
                    .collect(),
            )),
            AlbumScope::Ids(ids) => Ok(unpaged(self.find_albums_by_ids_impl(ids).await?)),
            AlbumScope::Library(lid) => Ok(unpaged(self.find_albums_by_library_impl(lid).await?)),
            AlbumScope::CoverKey(key) => {
                Ok(unpaged(self.find_albums_by_cover_key_impl(key).await?))
            }
            AlbumScope::BoundByIds {
                allowed,
                album_ids,
                library_id,
            } => Ok(unpaged(
                self.project_bound_albums_by_ids_impl(allowed, album_ids, library_id)
                    .await?,
            )),
            AlbumScope::BoundByArtist { allowed, artist_id } => Ok(unpaged(
                self.list_bound_albums_by_artist_impl(allowed, artist_id)
                    .await?,
            )),
            AlbumScope::BoundPaged {
                allowed,
                query,
                starred,
                play_stats,
            } => {
                self.query_bound_albums_impl(allowed, query, starred, play_stats)
                    .await
            }
        }
    }

    async fn query_artists(&self, scope: ArtistScope<'_>) -> DomainResult<PagedResult<Artist>> {
        match scope {
            ArtistScope::Id(id) => Ok(unpaged(
                self.find_artist_by_id_impl(id).await?.into_iter().collect(),
            )),
            ArtistScope::Name(name) => Ok(unpaged(
                self.find_artist_by_name_impl(name)
                    .await?
                    .into_iter()
                    .collect(),
            )),
            ArtistScope::Ids(ids) => Ok(unpaged(self.find_artists_by_ids_impl(ids).await?)),
            ArtistScope::BoundByIds {
                allowed,
                artist_ids,
                library_id,
            } => Ok(unpaged(
                self.project_bound_artists_by_ids_impl(allowed, artist_ids, library_id)
                    .await?,
            )),
            ArtistScope::BoundPaged { allowed, query } => {
                self.query_bound_artists_impl(allowed, query).await
            }
        }
    }

    async fn query_facets(&self, query: CatalogFacetQuery<'_>) -> DomainResult<CatalogFacetResult> {
        match query {
            CatalogFacetQuery::ActiveTrackIds => Ok(CatalogFacetResult::TrackIds(
                self.list_all_active_track_ids_impl().await?,
            )),
            CatalogFacetQuery::OverviewStats(allowed) => Ok(CatalogFacetResult::OverviewStats(
                self.get_bound_overview_stats_impl(allowed).await?,
            )),
            CatalogFacetQuery::LibraryTrackCounts(allowed) => {
                Ok(CatalogFacetResult::LibraryTrackCounts(
                    self.count_bound_tracks_by_library_impl(allowed).await?,
                ))
            }
            CatalogFacetQuery::Genres(allowed) => Ok(CatalogFacetResult::Genres(
                self.list_bound_genres_impl(allowed).await?,
            )),
            CatalogFacetQuery::Tags(Some(allowed)) => Ok(CatalogFacetResult::Tags(
                self.list_bound_tags_impl(allowed).await?,
            )),
            CatalogFacetQuery::Tags(None) => {
                Ok(CatalogFacetResult::Tags(self.list_tags_impl().await?))
            }
            CatalogFacetQuery::TrackTags(ids) => Ok(CatalogFacetResult::TrackTags(
                self.get_tags_for_tracks_impl(ids).await?,
            )),
            CatalogFacetQuery::HasBoundTarget { allowed, kind, id } => {
                let exists = match kind {
                    StarTargetKind::Track => {
                        self.has_bound_active_track_impl(allowed, TrackId(id))
                            .await?
                    }
                    StarTargetKind::Album => {
                        self.has_bound_active_album_impl(allowed, AlbumId(id))
                            .await?
                    }
                    StarTargetKind::Artist => {
                        self.has_bound_active_artist_impl(allowed, ArtistId(id))
                            .await?
                    }
                };
                Ok(CatalogFacetResult::Exists(exists))
            }
        }
    }

    async fn save(&self, mutation: CatalogMutation<'_>) -> DomainResult<()> {
        match mutation {
            CatalogMutation::Track(track) => self.save_track_impl(track).await,
            CatalogMutation::Album(album) => self.save_album_impl(album).await,
            CatalogMutation::Artist(artist) => self.save_artist_impl(artist).await,
            CatalogMutation::TrackTags { track_id, tags } => {
                let _ = self.set_track_tags_impl(track_id, tags).await?;
                Ok(())
            }
            CatalogMutation::RecomputeAggregates => self.recompute_catalog_aggregates_impl().await,
        }
    }

    async fn delete_tracks(&self, scope: TrackDeleteScope) -> DomainResult<()> {
        match scope {
            TrackDeleteScope::Id(id) => self.delete_track_impl(id).await,
            TrackDeleteScope::Library(lib_id) => self.delete_tracks_by_library_impl(lib_id).await,
        }
    }
}
