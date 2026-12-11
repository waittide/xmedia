use std::collections::HashSet;

use xmedia_core::domain::error::DomainResult;
use xmedia_core::domain::library::LibraryId;

use super::SqlxMusicCatalogRepository;
use super::sql::{
    SqlBuilder, TRACK_SELECT_COLUMNS, append_track_query_conditions, row_fields, row_to_track,
    track_order_by_sql, val_i64, val_uuid,
};
use crate::domain::catalog::{AlbumId, ArtistId, PagedResult, Track, TrackId, TrackQuery};

impl SqlxMusicCatalogRepository {
    pub(super) async fn find_track_by_id_impl(&self, id: TrackId) -> DomainResult<Option<Track>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id.0);
        let sql = format!(
            "SELECT {TRACK_SELECT_COLUMNS} FROM music_tracks t WHERE t.id = {p_id} LIMIT 1"
        );
        let row = b.exec_optional_row(sql, &self.db).await?;
        row.as_ref().map(row_to_track).transpose()
    }

    pub(super) async fn find_tracks_by_ids_impl(
        &self,
        ids: &[TrackId],
    ) -> DomainResult<Vec<Track>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut out = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(500) {
            let mut b = SqlBuilder::new(&self.db);
            let scope = b.bind_uuid_set("t.id", chunk.iter().map(|i| i.0), chunk.len());
            let sql = format!("SELECT {TRACK_SELECT_COLUMNS} FROM music_tracks t WHERE {scope}");
            let rows = b.exec_rows(sql, &self.db).await?;
            for row in &rows {
                out.push(row_to_track(row)?);
            }
        }
        Ok(out)
    }

    pub(super) async fn find_tracks_by_cover_key_impl(
        &self,
        cover_key: &str,
    ) -> DomainResult<Vec<Track>> {
        let clean = cover_key.trim();
        if clean.is_empty() {
            return Ok(Vec::new());
        }
        let mut b = SqlBuilder::new(&self.db);
        let p_key = b.bind_str(clean);
        let not_missing = b.not_missing("t.is_missing");
        let sql = format!(
            "SELECT {TRACK_SELECT_COLUMNS} FROM music_tracks t \
             WHERE t.cover_key = {p_key} AND {not_missing}"
        );
        let rows = b.exec_rows(sql, &self.db).await?;
        rows.iter().map(row_to_track).collect()
    }

    pub(super) async fn list_tracks_by_library_impl(
        &self,
        library_id: LibraryId,
    ) -> DomainResult<Vec<Track>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_lid = b.bind_uuid(library_id.0);
        let sql = format!(
            "SELECT {TRACK_SELECT_COLUMNS} FROM music_tracks t WHERE t.library_id = {p_lid}"
        );
        let rows = b.exec_rows(sql, &self.db).await?;
        rows.iter().map(row_to_track).collect()
    }

    pub(super) async fn list_all_active_track_ids_impl(&self) -> DomainResult<Vec<TrackId>> {
        let mut b = SqlBuilder::new(&self.db);
        let not_missing = b.not_missing("t.is_missing");
        let sql = format!("SELECT t.id FROM music_tracks t WHERE {not_missing}");
        let rows = b.exec_rows(sql, &self.db).await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            let f = row_fields(row)?;
            if let Some(first) = f.first() {
                out.push(TrackId(val_uuid(first)?));
            }
        }
        Ok(out)
    }

    pub(super) async fn query_tracks_impl(
        &self,
        query: &TrackQuery,
    ) -> DomainResult<PagedResult<Track>> {
        self.query_tracks_scoped_sql(None, query).await
    }

    pub(super) async fn query_bound_tracks_impl(
        &self,
        allowed_track_ids: &HashSet<TrackId>,
        query: &TrackQuery,
    ) -> DomainResult<PagedResult<Track>> {
        let page = query.page.max(1);
        let page_size = query.page_size.max(1);
        if allowed_track_ids.is_empty() {
            return Ok(PagedResult {
                items: Vec::new(),
                total: 0,
                page,
                page_size,
            });
        }
        self.query_tracks_scoped_sql(Some(allowed_track_ids), query)
            .await
    }

    async fn query_tracks_scoped_sql(
        &self,
        allowed: Option<&HashSet<TrackId>>,
        query: &TrackQuery,
    ) -> DomainResult<PagedResult<Track>> {
        let page = query.page.max(1);
        let page_size = query.page_size.max(1);
        let offset = u64::from(page - 1).saturating_mul(u64::from(page_size));

        let total = {
            let mut b = SqlBuilder::new(&self.db);
            let mut conds = Vec::new();
            append_track_query_conditions(&mut b, &mut conds, allowed, query);
            let where_sql = conds.join(" AND ");
            let sql = format!("SELECT COUNT(*) FROM music_tracks t WHERE {where_sql}");
            let rows = b.exec_rows(sql, &self.db).await?;
            rows.first()
                .and_then(|r| row_fields(r).ok())
                .and_then(|f| f.first())
                .and_then(|v| val_i64(v).ok())
                .and_then(|n| u64::try_from(n.max(0)).ok())
                .unwrap_or(0)
        };
        if total == 0 {
            return Ok(PagedResult {
                items: Vec::new(),
                total: 0,
                page,
                page_size,
            });
        }

        let order_sql = track_order_by_sql(query.sort_by, query.sort_order);
        let mut b = SqlBuilder::new(&self.db);
        let mut conds = Vec::new();
        append_track_query_conditions(&mut b, &mut conds, allowed, query);
        let where_sql = conds.join(" AND ");
        let p_limit = b.bind_val(i64::from(page_size));
        let p_offset = b.bind_val(i64::try_from(offset).unwrap_or(i64::MAX));
        let sql = format!(
            "SELECT {TRACK_SELECT_COLUMNS} FROM music_tracks t \
             WHERE {where_sql} ORDER BY {order_sql} LIMIT {p_limit} OFFSET {p_offset}"
        );
        let rows = b.exec_rows(sql, &self.db).await?;
        let items = rows
            .iter()
            .map(row_to_track)
            .collect::<DomainResult<Vec<_>>>()?;
        Ok(PagedResult {
            items,
            total,
            page,
            page_size,
        })
    }

    pub(super) async fn list_bound_tracks_offset_impl(
        &self,
        allowed_track_ids: &HashSet<TrackId>,
        query: &TrackQuery,
        offset: u32,
        limit: u32,
    ) -> DomainResult<Vec<Track>> {
        if allowed_track_ids.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let order_sql = track_order_by_sql(query.sort_by, query.sort_order);
        let mut b = SqlBuilder::new(&self.db);
        let mut conds = Vec::new();
        append_track_query_conditions(&mut b, &mut conds, Some(allowed_track_ids), query);
        let where_sql = conds.join(" AND ");
        let p_limit = b.bind_val(i64::from(limit));
        let p_offset = b.bind_val(i64::from(offset));
        let sql = format!(
            "SELECT {TRACK_SELECT_COLUMNS} FROM music_tracks t \
             WHERE {where_sql} ORDER BY {order_sql} LIMIT {p_limit} OFFSET {p_offset}"
        );
        let rows = b.exec_rows(sql, &self.db).await?;
        rows.iter().map(row_to_track).collect()
    }

    pub(super) async fn list_random_bound_tracks_impl(
        &self,
        allowed_track_ids: &HashSet<TrackId>,
        size: u32,
        library_id: Option<LibraryId>,
        genre: Option<&str>,
        from_year: Option<i32>,
        to_year: Option<i32>,
    ) -> DomainResult<Vec<Track>> {
        if allowed_track_ids.is_empty() || size == 0 {
            return Ok(Vec::new());
        }
        let query = TrackQuery {
            library_id,
            genre: genre.map(str::to_string),
            year_from: from_year,
            year_to: to_year,
            ..Default::default()
        };
        let mut b = SqlBuilder::new(&self.db);
        let mut conds = Vec::new();
        append_track_query_conditions(&mut b, &mut conds, Some(allowed_track_ids), &query);
        let where_sql = conds.join(" AND ");
        let rand_sql = b.random_order_sql();
        let p_limit = b.bind_val(i64::from(size.clamp(1, 500)));
        let sql = format!(
            "SELECT {TRACK_SELECT_COLUMNS} FROM music_tracks t \
             WHERE {where_sql} ORDER BY {rand_sql} LIMIT {p_limit}"
        );
        let rows = b.exec_rows(sql, &self.db).await?;
        rows.iter().map(row_to_track).collect()
    }

    pub(super) async fn list_bound_tracks_by_album_impl(
        &self,
        allowed_track_ids: &HashSet<TrackId>,
        album_id: AlbumId,
    ) -> DomainResult<Vec<Track>> {
        if allowed_track_ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut b = SqlBuilder::new(&self.db);
        let p_alb = b.bind_uuid(album_id.0);
        let not_missing = b.not_missing("t.is_missing");
        let sql = format!(
            "SELECT {TRACK_SELECT_COLUMNS} FROM music_tracks t \
             WHERE t.album_id = {p_alb} AND {not_missing} \
             ORDER BY COALESCE(t.disc_number, 1) ASC, COALESCE(t.track_number, 4294967295) ASC, LOWER(t.title) ASC"
        );
        let rows = b.exec_rows(sql, &self.db).await?;
        let mut out = Vec::new();
        for row in &rows {
            let tr = row_to_track(row)?;
            if allowed_track_ids.contains(&tr.id) {
                out.push(tr);
            }
        }
        Ok(out)
    }

    pub(super) async fn list_bound_tracks_by_artist_impl(
        &self,
        allowed_track_ids: &HashSet<TrackId>,
        artist_id: ArtistId,
    ) -> DomainResult<Vec<Track>> {
        if allowed_track_ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut b = SqlBuilder::new(&self.db);
        let not_missing = b.not_missing("t.is_missing");
        let p_ar1 = b.bind_uuid(artist_id.0);
        let p_ar2 = b.bind_uuid(artist_id.0);
        let sql = format!(
            "SELECT {TRACK_SELECT_COLUMNS} FROM music_tracks t \
             WHERE {not_missing} AND (t.artist_id = {p_ar1} OR t.album_artist_id = {p_ar2}) \
             ORDER BY LOWER(t.title) ASC"
        );
        let rows = b.exec_rows(sql, &self.db).await?;
        let mut out = Vec::new();
        for row in &rows {
            let tr = row_to_track(row)?;
            if allowed_track_ids.contains(&tr.id) {
                out.push(tr);
            }
        }
        Ok(out)
    }

    pub(super) async fn list_tracks_by_album_impl(
        &self,
        album_id: AlbumId,
    ) -> DomainResult<Vec<Track>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_alb = b.bind_uuid(album_id.0);
        let not_missing = b.not_missing("t.is_missing");
        let sql = format!(
            "SELECT {TRACK_SELECT_COLUMNS} FROM music_tracks t \
             WHERE t.album_id = {p_alb} AND {not_missing} \
             ORDER BY COALESCE(t.disc_number, 1) ASC, COALESCE(t.track_number, 4294967295) ASC, LOWER(t.title) ASC"
        );
        let rows = b.exec_rows(sql, &self.db).await?;
        rows.iter().map(row_to_track).collect()
    }

    pub(super) async fn list_tracks_by_artist_impl(
        &self,
        artist_id: ArtistId,
    ) -> DomainResult<Vec<Track>> {
        let mut b = SqlBuilder::new(&self.db);
        let not_missing = b.not_missing("t.is_missing");
        let p_ar1 = b.bind_uuid(artist_id.0);
        let p_ar2 = b.bind_uuid(artist_id.0);
        let sql = format!(
            "SELECT {TRACK_SELECT_COLUMNS} FROM music_tracks t \
             WHERE {not_missing} AND (t.artist_id = {p_ar1} OR t.album_artist_id = {p_ar2}) \
             ORDER BY LOWER(t.title) ASC"
        );
        let rows = b.exec_rows(sql, &self.db).await?;
        rows.iter().map(row_to_track).collect()
    }

    pub(super) async fn save_track_impl(&self, track: &Track) -> DomainResult<()> {
        let mut probe = SqlBuilder::new(&self.db);
        let p_probe = probe.bind_uuid(track.id.0);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM music_tracks WHERE id = {p_probe} LIMIT 1"),
                &self.db,
            )
            .await?
            .is_some();

        let track_num = track.track_number.map(i64::from);
        let disc_num = track.disc_number.map(i64::from);
        let year = track.year.map(i64::from);
        let duration_secs = i64::from(track.duration_secs);
        let bit_rate = track.bit_rate_kbps.map(i64::from);
        let sample_rate = track.sample_rate_hz.map(i64::from);
        let bit_depth = track.bit_depth.map(i64::from);
        let channels = track.channels.map(i64::from);
        let file_size = i64::try_from(track.file_size).unwrap_or(i64::MAX);

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_lib = b.bind_uuid(track.library_id.0);
            let p_alb = b.bind_uuid(track.album_id.0);
            let p_ar = b.bind_uuid(track.artist_id.0);
            let p_aa = b.bind_uuid(track.album_artist_id.0);
            let p_title = b.bind_str(&track.title);
            let p_ar_name = b.bind_str(&track.artist_name);
            let p_aa_name = b.bind_str(&track.album_artist_name);
            let p_alb_title = b.bind_str(&track.album_title);
            let p_tn = b.bind_opt_i64(track_num);
            let p_dn = b.bind_opt_i64(disc_num);
            let p_year = b.bind_opt_i64(year);
            let p_genre = b.bind_opt_str(track.genre.as_deref());
            let p_dur = b.bind_i64(duration_secs);
            let p_br = b.bind_opt_i64(bit_rate);
            let p_sr = b.bind_opt_i64(sample_rate);
            let p_bd = b.bind_opt_i64(bit_depth);
            let p_ch = b.bind_opt_i64(channels);
            let p_fmt = b.bind_str(track.format.to_string());
            let p_fs = b.bind_i64(file_size);
            let p_fh = b.bind_str(&track.file_hash);
            let p_rg = b.bind_json(&track.replay_gain)?;
            let p_el = b.bind_bool(track.has_embedded_lyrics);
            let p_sl = b.bind_bool(track.has_sidecar_lyrics);
            let p_comp = b.bind_bool(track.is_compilation);
            let p_cover = b.bind_opt_str(track.cover_key.as_deref());
            let p_src = b.bind_json(&track.source)?;
            let p_miss = b.bind_bool(track.is_missing);
            let p_upd = b.bind_timestamp(track.updated_at);
            let p_id = b.bind_uuid(track.id.0);
            let sql = format!(
                "UPDATE music_tracks SET \
                 library_id = {p_lib}, album_id = {p_alb}, artist_id = {p_ar}, \
                 album_artist_id = {p_aa}, title = {p_title}, artist_name = {p_ar_name}, \
                 album_artist_name = {p_aa_name}, album_title = {p_alb_title}, \
                 track_number = {p_tn}, disc_number = {p_dn}, year = {p_year}, genre = {p_genre}, \
                 duration_secs = {p_dur}, bit_rate_kbps = {p_br}, sample_rate_hz = {p_sr}, \
                 bit_depth = {p_bd}, channels = {p_ch}, format = {p_fmt}, file_size = {p_fs}, \
                 file_hash = {p_fh}, replay_gain = {p_rg}, has_embedded_lyrics = {p_el}, \
                 has_sidecar_lyrics = {p_sl}, is_compilation = {p_comp}, cover_key = {p_cover}, \
                 source = {p_src}, is_missing = {p_miss}, updated_at = {p_upd} \
                 WHERE id = {p_id}"
            );
            b.exec_stmt(sql, &self.db).await?;
        } else {
            let p_id = b.bind_uuid(track.id.0);
            let p_lib = b.bind_uuid(track.library_id.0);
            let p_alb = b.bind_uuid(track.album_id.0);
            let p_ar = b.bind_uuid(track.artist_id.0);
            let p_aa = b.bind_uuid(track.album_artist_id.0);
            let p_title = b.bind_str(&track.title);
            let p_ar_name = b.bind_str(&track.artist_name);
            let p_aa_name = b.bind_str(&track.album_artist_name);
            let p_alb_title = b.bind_str(&track.album_title);
            let p_tn = b.bind_opt_i64(track_num);
            let p_dn = b.bind_opt_i64(disc_num);
            let p_year = b.bind_opt_i64(year);
            let p_genre = b.bind_opt_str(track.genre.as_deref());
            let p_dur = b.bind_i64(duration_secs);
            let p_br = b.bind_opt_i64(bit_rate);
            let p_sr = b.bind_opt_i64(sample_rate);
            let p_bd = b.bind_opt_i64(bit_depth);
            let p_ch = b.bind_opt_i64(channels);
            let p_fmt = b.bind_str(track.format.to_string());
            let p_fs = b.bind_i64(file_size);
            let p_fh = b.bind_str(&track.file_hash);
            let p_rg = b.bind_json(&track.replay_gain)?;
            let p_el = b.bind_bool(track.has_embedded_lyrics);
            let p_sl = b.bind_bool(track.has_sidecar_lyrics);
            let p_comp = b.bind_bool(track.is_compilation);
            let p_cover = b.bind_opt_str(track.cover_key.as_deref());
            let p_src = b.bind_json(&track.source)?;
            let p_miss = b.bind_bool(track.is_missing);
            let p_cre = b.bind_timestamp(track.created_at);
            let p_upd = b.bind_timestamp(track.updated_at);
            let sql = format!(
                "INSERT INTO music_tracks \
                 (id, library_id, album_id, artist_id, album_artist_id, title, artist_name, \
                  album_artist_name, album_title, track_number, disc_number, year, genre, \
                  duration_secs, bit_rate_kbps, sample_rate_hz, bit_depth, channels, format, \
                  file_size, file_hash, replay_gain, has_embedded_lyrics, has_sidecar_lyrics, \
                  is_compilation, cover_key, source, is_missing, created_at, updated_at) \
                 VALUES ({p_id}, {p_lib}, {p_alb}, {p_ar}, {p_aa}, {p_title}, {p_ar_name}, \
                         {p_aa_name}, {p_alb_title}, {p_tn}, {p_dn}, {p_year}, {p_genre}, \
                         {p_dur}, {p_br}, {p_sr}, {p_bd}, {p_ch}, {p_fmt}, \
                         {p_fs}, {p_fh}, {p_rg}, {p_el}, {p_sl}, \
                         {p_comp}, {p_cover}, {p_src}, {p_miss}, {p_cre}, {p_upd})"
            );
            b.exec_stmt(sql, &self.db).await?;
        }
        Ok(())
    }

    pub(super) async fn delete_track_impl(&self, id: TrackId) -> DomainResult<()> {
        let mut b1 = SqlBuilder::new(&self.db);
        let p1 = b1.bind_uuid(id.0);
        b1.exec_stmt(
            format!("DELETE FROM music_track_tags WHERE track_id = {p1}"),
            &self.db,
        )
        .await?;

        let mut b2 = SqlBuilder::new(&self.db);
        let p2 = b2.bind_uuid(id.0);
        b2.exec_stmt(
            format!("DELETE FROM music_tracks WHERE id = {p2}"),
            &self.db,
        )
        .await?;
        Ok(())
    }

    pub(super) async fn delete_tracks_by_library_impl(
        &self,
        library_id: LibraryId,
    ) -> DomainResult<()> {
        let mut b1 = SqlBuilder::new(&self.db);
        let p1 = b1.bind_uuid(library_id.0);
        b1.exec_stmt(
            format!(
                "DELETE FROM music_track_tags WHERE track_id IN \
                 (SELECT id FROM music_tracks WHERE library_id = {p1})"
            ),
            &self.db,
        )
        .await?;

        let mut b2 = SqlBuilder::new(&self.db);
        let p2 = b2.bind_uuid(library_id.0);
        b2.exec_stmt(
            format!("DELETE FROM music_tracks WHERE library_id = {p2}"),
            &self.db,
        )
        .await?;
        Ok(())
    }
}
