use std::collections::HashMap;

use xmedia_core::domain::error::DomainResult;
use xmedia_core::domain::library::LibraryId;

use super::SqlxMusicCatalogRepository;
use super::sql::{
    ALBUM_SELECT_COLUMNS, ARTIST_SELECT_COLUMNS, SqlBuilder, TRACK_SELECT_COLUMNS,
    row_to_projected_album, row_to_projected_artist, row_to_track,
};
use crate::domain::catalog::{Album, AlbumId, Artist, ArtistId, Track};

impl SqlxMusicCatalogRepository {
    pub(super) async fn find_album_by_id_impl(&self, id: AlbumId) -> DomainResult<Option<Album>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id.0);
        let sql = format!(
            "SELECT {ALBUM_SELECT_COLUMNS} FROM music_albums a WHERE a.id = {p_id} LIMIT 1"
        );
        let row = b.exec_optional_row(sql, &self.db).await?;
        row.as_ref().map(row_to_projected_album).transpose()
    }

    pub(super) async fn find_album_by_key_impl(
        &self,
        album_key: &str,
    ) -> DomainResult<Option<Album>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_key = b.bind_str(album_key);
        let sql = format!(
            "SELECT {ALBUM_SELECT_COLUMNS} FROM music_albums a WHERE a.album_key = {p_key} LIMIT 1"
        );
        let row = b.exec_optional_row(sql, &self.db).await?;
        row.as_ref().map(row_to_projected_album).transpose()
    }

    pub(super) async fn find_albums_by_ids_impl(
        &self,
        ids: &[AlbumId],
    ) -> DomainResult<Vec<Album>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut out = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(500) {
            let mut b = SqlBuilder::new(&self.db);
            let scope = b.bind_uuid_set("a.id", chunk.iter().map(|i| i.0), chunk.len());
            let sql = format!("SELECT {ALBUM_SELECT_COLUMNS} FROM music_albums a WHERE {scope}");
            let rows = b.exec_rows(sql, &self.db).await?;
            for row in &rows {
                out.push(row_to_projected_album(row)?);
            }
        }
        Ok(out)
    }

    pub(super) async fn find_albums_by_library_impl(
        &self,
        library_id: LibraryId,
    ) -> DomainResult<Vec<Album>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_lid = b.bind_uuid(library_id.0);
        let sql = format!(
            "SELECT {ALBUM_SELECT_COLUMNS} FROM music_albums a WHERE a.library_id = {p_lid}"
        );
        let rows = b.exec_rows(sql, &self.db).await?;
        rows.iter().map(row_to_projected_album).collect()
    }

    pub(super) async fn find_albums_by_cover_key_impl(
        &self,
        cover_key: &str,
    ) -> DomainResult<Vec<Album>> {
        let clean = cover_key.trim();
        if clean.is_empty() {
            return Ok(Vec::new());
        }
        let mut b = SqlBuilder::new(&self.db);
        let p_key = b.bind_str(clean);
        let sql = format!(
            "SELECT {ALBUM_SELECT_COLUMNS} FROM music_albums a WHERE a.cover_key = {p_key}"
        );
        let rows = b.exec_rows(sql, &self.db).await?;
        rows.iter().map(row_to_projected_album).collect()
    }

    pub(super) async fn save_album_impl(&self, album: &Album) -> DomainResult<()> {
        let mut probe = SqlBuilder::new(&self.db);
        let p_probe = probe.bind_uuid(album.id.0);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM music_albums WHERE id = {p_probe} LIMIT 1"),
                &self.db,
            )
            .await?
            .is_some();

        let year = album.year.map(i64::from);
        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_lib = b.bind_uuid(album.library_id.0);
            let p_key = b.bind_str(&album.album_key);
            let p_title = b.bind_str(&album.title);
            let p_aa_id = b.bind_uuid(album.album_artist_id.0);
            let p_aa_name = b.bind_str(&album.album_artist_name);
            let p_year = b.bind_opt_i64(year);
            let p_genre = b.bind_opt_str(album.genre.as_deref());
            let p_disc = b.bind_i64(i64::from(album.disc_count));
            let p_tracks = b.bind_i64(i64::from(album.track_count));
            let p_dur = b.bind_i64(i64::from(album.duration_secs));
            let p_comp = b.bind_bool(album.is_compilation);
            let p_cover = b.bind_opt_str(album.cover_key.as_deref());
            let p_updated = b.bind_timestamp(album.updated_at);
            let p_id = b.bind_uuid(album.id.0);
            let sql = format!(
                "UPDATE music_albums SET library_id = {p_lib}, album_key = {p_key}, title = {p_title}, \
                 album_artist_id = {p_aa_id}, album_artist_name = {p_aa_name}, year = {p_year}, \
                 genre = {p_genre}, disc_count = {p_disc}, track_count = {p_tracks}, \
                 duration_secs = {p_dur}, is_compilation = {p_comp}, cover_key = {p_cover}, \
                 updated_at = {p_updated} WHERE id = {p_id}"
            );
            b.exec_stmt(sql, &self.db).await?;
        } else {
            let p_id = b.bind_uuid(album.id.0);
            let p_lib = b.bind_uuid(album.library_id.0);
            let p_key = b.bind_str(&album.album_key);
            let p_title = b.bind_str(&album.title);
            let p_aa_id = b.bind_uuid(album.album_artist_id.0);
            let p_aa_name = b.bind_str(&album.album_artist_name);
            let p_year = b.bind_opt_i64(year);
            let p_genre = b.bind_opt_str(album.genre.as_deref());
            let p_disc = b.bind_i64(i64::from(album.disc_count));
            let p_tracks = b.bind_i64(i64::from(album.track_count));
            let p_dur = b.bind_i64(i64::from(album.duration_secs));
            let p_comp = b.bind_bool(album.is_compilation);
            let p_cover = b.bind_opt_str(album.cover_key.as_deref());
            let p_created = b.bind_timestamp(album.created_at);
            let p_updated = b.bind_timestamp(album.updated_at);
            let sql = format!(
                "INSERT INTO music_albums \
                 (id, library_id, album_key, title, album_artist_id, album_artist_name, year, \
                  genre, disc_count, track_count, duration_secs, is_compilation, cover_key, \
                  created_at, updated_at) \
                 VALUES ({p_id}, {p_lib}, {p_key}, {p_title}, {p_aa_id}, {p_aa_name}, {p_year}, \
                         {p_genre}, {p_disc}, {p_tracks}, {p_dur}, {p_comp}, {p_cover}, \
                         {p_created}, {p_updated})"
            );
            b.exec_stmt(sql, &self.db).await?;
        }
        Ok(())
    }

    pub(super) async fn find_artist_by_id_impl(
        &self,
        id: ArtistId,
    ) -> DomainResult<Option<Artist>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id.0);
        let sql = format!(
            "SELECT {ARTIST_SELECT_COLUMNS} FROM music_artists ar WHERE ar.id = {p_id} LIMIT 1"
        );
        let row = b.exec_optional_row(sql, &self.db).await?;
        row.as_ref().map(row_to_projected_artist).transpose()
    }

    pub(super) async fn find_artist_by_name_impl(
        &self,
        name: &str,
    ) -> DomainResult<Option<Artist>> {
        let lower = name.trim().to_lowercase();
        let mut b = SqlBuilder::new(&self.db);
        let p_lower = b.bind_str(lower);
        let sql = format!(
            "SELECT {ARTIST_SELECT_COLUMNS} FROM music_artists ar WHERE ar.name_lower = {p_lower} LIMIT 1"
        );
        let row = b.exec_optional_row(sql, &self.db).await?;
        row.as_ref().map(row_to_projected_artist).transpose()
    }

    pub(super) async fn find_artists_by_ids_impl(
        &self,
        ids: &[ArtistId],
    ) -> DomainResult<Vec<Artist>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut out = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(500) {
            let mut b = SqlBuilder::new(&self.db);
            let scope = b.bind_uuid_set("ar.id", chunk.iter().map(|i| i.0), chunk.len());
            let sql = format!("SELECT {ARTIST_SELECT_COLUMNS} FROM music_artists ar WHERE {scope}");
            let rows = b.exec_rows(sql, &self.db).await?;
            for row in &rows {
                out.push(row_to_projected_artist(row)?);
            }
        }
        Ok(out)
    }

    pub(super) async fn save_artist_impl(&self, artist: &Artist) -> DomainResult<()> {
        let mut probe = SqlBuilder::new(&self.db);
        let p_probe = probe.bind_uuid(artist.id.0);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM music_artists WHERE id = {p_probe} LIMIT 1"),
                &self.db,
            )
            .await?
            .is_some();

        let lower = artist.name.trim().to_lowercase();
        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_name = b.bind_str(&artist.name);
            let p_lower = b.bind_str(lower);
            let p_is_aa = b.bind_bool(artist.is_album_artist);
            let p_is_tr = b.bind_bool(artist.is_track_artist);
            let p_alb_cnt = b.bind_i64(i64::from(artist.album_count));
            let p_tr_cnt = b.bind_i64(i64::from(artist.track_count));
            let p_cover = b.bind_opt_str(artist.cover_key.as_deref());
            let p_updated = b.bind_timestamp(artist.updated_at);
            let p_id = b.bind_uuid(artist.id.0);
            let sql = format!(
                "UPDATE music_artists SET name = {p_name}, name_lower = {p_lower}, \
                 is_album_artist = {p_is_aa}, is_track_artist = {p_is_tr}, \
                 album_count = {p_alb_cnt}, track_count = {p_tr_cnt}, \
                 cover_key = {p_cover}, updated_at = {p_updated} WHERE id = {p_id}"
            );
            b.exec_stmt(sql, &self.db).await?;
        } else {
            let p_id = b.bind_uuid(artist.id.0);
            let p_name = b.bind_str(&artist.name);
            let p_lower = b.bind_str(lower);
            let p_is_aa = b.bind_bool(artist.is_album_artist);
            let p_is_tr = b.bind_bool(artist.is_track_artist);
            let p_alb_cnt = b.bind_i64(i64::from(artist.album_count));
            let p_tr_cnt = b.bind_i64(i64::from(artist.track_count));
            let p_cover = b.bind_opt_str(artist.cover_key.as_deref());
            let p_created = b.bind_timestamp(artist.created_at);
            let p_updated = b.bind_timestamp(artist.updated_at);
            let sql = format!(
                "INSERT INTO music_artists \
                 (id, name, name_lower, is_album_artist, is_track_artist, album_count, \
                  track_count, cover_key, created_at, updated_at) \
                 VALUES ({p_id}, {p_name}, {p_lower}, {p_is_aa}, {p_is_tr}, {p_alb_cnt}, \
                         {p_tr_cnt}, {p_cover}, {p_created}, {p_updated})"
            );
            b.exec_stmt(sql, &self.db).await?;
        }
        Ok(())
    }

    pub(super) async fn recompute_catalog_aggregates_impl(&self) -> DomainResult<()> {
        let active_tracks: Vec<Track> = {
            let mut b = SqlBuilder::new(&self.db);
            let not_missing = b.not_missing("t.is_missing");
            let sql =
                format!("SELECT {TRACK_SELECT_COLUMNS} FROM music_tracks t WHERE {not_missing}");
            let rows = b.exec_rows(sql, &self.db).await?;
            rows.iter()
                .map(row_to_track)
                .collect::<DomainResult<Vec<_>>>()?
        };

        #[derive(Default)]
        struct AlbumAcc {
            track_count: u32,
            duration_secs: u32,
            max_disc: u32,
            year: Option<i32>,
            genre: Option<String>,
            cover_key: Option<String>,
        }

        let mut album_acc: HashMap<AlbumId, AlbumAcc> = HashMap::new();
        for tr in &active_tracks {
            let acc = album_acc.entry(tr.album_id).or_default();
            acc.track_count += 1;
            acc.duration_secs = acc.duration_secs.saturating_add(tr.duration_secs);
            acc.max_disc = acc.max_disc.max(tr.disc_number.unwrap_or(1));
            if acc.year.is_none() {
                acc.year = tr.year;
            }
            if acc.genre.is_none() {
                acc.genre = tr.genre.clone();
            }
            if acc.cover_key.is_none() {
                acc.cover_key = tr.cover_key.clone();
            }
        }

        let all_albums: Vec<Album> = {
            let b = SqlBuilder::new(&self.db);
            let rows = b
                .exec_rows(
                    format!("SELECT {ALBUM_SELECT_COLUMNS} FROM music_albums a"),
                    &self.db,
                )
                .await?;
            rows.iter()
                .map(row_to_projected_album)
                .collect::<DomainResult<Vec<_>>>()?
        };
        let mut active_albums_by_artist: HashMap<ArtistId, u32> = HashMap::new();

        for rec in all_albums {
            if let Some(acc) = album_acc.get(&rec.id) {
                let new_track_count = acc.track_count;
                let new_duration_secs = acc.duration_secs;
                let new_disc_count = acc.max_disc.max(1);
                let new_year = rec.year.or(acc.year);
                let new_genre = rec.genre.clone().or_else(|| acc.genre.clone());
                let new_cover_key = rec.cover_key.clone().or_else(|| acc.cover_key.clone());
                *active_albums_by_artist
                    .entry(rec.album_artist_id)
                    .or_default() += 1;

                let changed = rec.track_count != new_track_count
                    || rec.duration_secs != new_duration_secs
                    || rec.disc_count != new_disc_count
                    || rec.year != new_year
                    || rec.genre != new_genre
                    || rec.cover_key != new_cover_key;
                if changed {
                    let mut b = SqlBuilder::new(&self.db);
                    let p_tc = b.bind_i64(i64::from(new_track_count));
                    let p_dur = b.bind_i64(i64::from(new_duration_secs));
                    let p_disc = b.bind_i64(i64::from(new_disc_count));
                    let p_year = b.bind_opt_i64(new_year.map(i64::from));
                    let p_genre = b.bind_opt_str(new_genre.as_deref());
                    let p_cover = b.bind_opt_str(new_cover_key.as_deref());
                    let p_id = b.bind_uuid(rec.id.0);
                    let sql = format!(
                        "UPDATE music_albums SET track_count = {p_tc}, duration_secs = {p_dur}, \
                         disc_count = {p_disc}, year = {p_year}, genre = {p_genre}, \
                         cover_key = {p_cover} WHERE id = {p_id}"
                    );
                    b.exec_stmt(sql, &self.db).await?;
                }
            } else {
                let mut b = SqlBuilder::new(&self.db);
                let p_id = b.bind_uuid(rec.id.0);
                b.exec_stmt(
                    format!("DELETE FROM music_albums WHERE id = {p_id}"),
                    &self.db,
                )
                .await?;
            }
        }

        #[derive(Default)]
        struct ArtistAcc {
            track_count: u32,
            is_track_artist: bool,
            is_album_artist: bool,
            cover_key: Option<String>,
        }

        let mut artist_acc: HashMap<ArtistId, ArtistAcc> = HashMap::new();
        for tr in &active_tracks {
            {
                let a = artist_acc.entry(tr.artist_id).or_default();
                a.track_count += 1;
                a.is_track_artist = true;
                if a.cover_key.is_none() {
                    a.cover_key = tr.cover_key.clone();
                }
            }
            {
                let aa = artist_acc.entry(tr.album_artist_id).or_default();
                aa.is_album_artist = true;
                if tr.album_artist_id != tr.artist_id {
                    aa.track_count += 1;
                }
                if aa.cover_key.is_none() {
                    aa.cover_key = tr.cover_key.clone();
                }
            }
        }

        let all_artists: Vec<Artist> = {
            let b = SqlBuilder::new(&self.db);
            let rows = b
                .exec_rows(
                    format!("SELECT {ARTIST_SELECT_COLUMNS} FROM music_artists ar"),
                    &self.db,
                )
                .await?;
            rows.iter()
                .map(row_to_projected_artist)
                .collect::<DomainResult<Vec<_>>>()?
        };
        for rec in all_artists {
            let album_cnt = active_albums_by_artist.get(&rec.id).copied().unwrap_or(0);
            if let Some(acc) = artist_acc.get(&rec.id) {
                let new_album_count = album_cnt;
                let new_track_count = acc.track_count;
                let new_is_album_artist = acc.is_album_artist || album_cnt > 0;
                let new_is_track_artist = acc.is_track_artist;
                let new_cover_key = rec.cover_key.clone().or_else(|| acc.cover_key.clone());

                let changed = rec.album_count != new_album_count
                    || rec.track_count != new_track_count
                    || rec.is_album_artist != new_is_album_artist
                    || rec.is_track_artist != new_is_track_artist
                    || rec.cover_key != new_cover_key;
                if changed {
                    let mut b = SqlBuilder::new(&self.db);
                    let p_ac = b.bind_i64(i64::from(new_album_count));
                    let p_tc = b.bind_i64(i64::from(new_track_count));
                    let p_iaa = b.bind_bool(new_is_album_artist);
                    let p_itr = b.bind_bool(new_is_track_artist);
                    let p_cover = b.bind_opt_str(new_cover_key.as_deref());
                    let p_id = b.bind_uuid(rec.id.0);
                    let sql = format!(
                        "UPDATE music_artists SET album_count = {p_ac}, track_count = {p_tc}, \
                         is_album_artist = {p_iaa}, is_track_artist = {p_itr}, \
                         cover_key = {p_cover} WHERE id = {p_id}"
                    );
                    b.exec_stmt(sql, &self.db).await?;
                }
            } else {
                let mut b = SqlBuilder::new(&self.db);
                let p_id = b.bind_uuid(rec.id.0);
                b.exec_stmt(
                    format!("DELETE FROM music_artists WHERE id = {p_id}"),
                    &self.db,
                )
                .await?;
            }
        }

        Ok(())
    }
}
