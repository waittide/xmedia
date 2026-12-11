use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::LibraryId;
use xmedia_core::infra::persistence::sql::{
    SqlBuilder, SqlValue, row_fields, val_bool, val_i64, val_json, val_opt_f64, val_opt_i64,
    val_opt_string, val_opt_uuid, val_string, val_timestamp, val_uuid,
};

use crate::domain::id::{ShowId, VideoId};
use crate::domain::video::{VideoContainer, VideoItem, VideoQueryFilter, sort_episode_items};

use super::SqlxVideoCatalogRepository;

const VIDEO_COLS: &str = "id, library_id, show_id, show_title, season_number, episode_number, \
    title, original_title, summary, year, rating, studio, premiered, content_rating, \
    genres, tags, container, file_size, file_hash, duration_secs, bit_rate_kbps, \
    width, height, video_codec, audio_streams, subtitle_streams, poster_key, source, \
    is_missing, created_at, updated_at";

impl SqlxVideoCatalogRepository {
    pub(super) fn video_row_to_domain(row: &SqlValue) -> DomainResult<VideoItem> {
        let f = row_fields(row)?;
        if f.len() < 31 {
            return Err(DomainError::Persistence("short video_items row".into()));
        }
        let container = val_string(&f[16])?
            .parse::<VideoContainer>()
            .unwrap_or(VideoContainer::Mp4);
        Ok(VideoItem {
            id: VideoId(val_uuid(&f[0])?),
            library_id: LibraryId(val_uuid(&f[1])?),
            show_id: val_opt_uuid(&f[2])?.map(ShowId),
            show_title: val_opt_string(&f[3])?,
            season_number: val_opt_i64(&f[4])?.and_then(|v| u32::try_from(v).ok()),
            episode_number: val_opt_i64(&f[5])?.and_then(|v| u32::try_from(v).ok()),
            title: val_string(&f[6])?,
            original_title: val_opt_string(&f[7])?,
            summary: val_string(&f[8])?,
            year: val_opt_i64(&f[9])?.and_then(|y| i32::try_from(y).ok()),
            rating: val_opt_f64(&f[10])?,
            studio: val_opt_string(&f[11])?,
            premiered: val_opt_string(&f[12])?,
            content_rating: val_opt_string(&f[13])?,
            genres: val_json(&f[14])?,
            tags: val_json(&f[15])?,
            container,
            file_size: u64::try_from(val_i64(&f[17])?.max(0)).unwrap_or(0),
            file_hash: val_string(&f[18])?,
            duration_secs: u32::try_from(val_i64(&f[19])?.max(0)).unwrap_or(0),
            bit_rate_kbps: val_opt_i64(&f[20])?.and_then(|b| u32::try_from(b).ok()),
            width: val_opt_i64(&f[21])?.and_then(|w| u32::try_from(w).ok()),
            height: val_opt_i64(&f[22])?.and_then(|h| u32::try_from(h).ok()),
            video_codec: val_opt_string(&f[23])?,
            audio_streams: val_json(&f[24])?,
            subtitle_streams: val_json(&f[25])?,
            poster_key: val_opt_string(&f[26])?,
            source: val_json(&f[27])?,
            is_missing: val_bool(&f[28])?,
            created_at: val_timestamp(&f[29])?,
            updated_at: val_timestamp(&f[30])?,
        })
    }

    pub(super) async fn find_video_by_id_impl(
        &self,
        id: VideoId,
    ) -> DomainResult<Option<VideoItem>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id.0);
        let row = b
            .exec_optional_row(
                format!("SELECT {VIDEO_COLS} FROM video_items WHERE id = {p_id} LIMIT 1"),
                &self.db,
            )
            .await?;
        row.as_ref().map(Self::video_row_to_domain).transpose()
    }

    pub(super) async fn find_videos_by_ids_impl(
        &self,
        ids: &[VideoId],
    ) -> DomainResult<Vec<VideoItem>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut b = SqlBuilder::new(&self.db);
        let in_ids = b.bind_uuid_set("id", ids.iter().map(|i| i.0), ids.len());
        let rows = b
            .exec_rows(
                format!("SELECT {VIDEO_COLS} FROM video_items WHERE {in_ids}"),
                &self.db,
            )
            .await?;
        rows.iter().map(Self::video_row_to_domain).collect()
    }

    pub(super) async fn find_videos_by_poster_key_impl(
        &self,
        poster_key: &str,
    ) -> DomainResult<Vec<VideoItem>> {
        let clean = poster_key.trim();
        if clean.is_empty() {
            return Ok(Vec::new());
        }
        let mut b = SqlBuilder::new(&self.db);
        let p_key = b.bind_str(clean);
        let not_missing = b.not_missing("is_missing");
        let rows = b
            .exec_rows(
                format!(
                    "SELECT {VIDEO_COLS} FROM video_items WHERE poster_key = {p_key} AND {not_missing}"
                ),
                &self.db,
            )
            .await?;
        rows.iter().map(Self::video_row_to_domain).collect()
    }

    pub(super) async fn list_videos_impl(
        &self,
        filter: &VideoQueryFilter,
    ) -> DomainResult<Vec<VideoItem>> {
        let mut b = SqlBuilder::new(&self.db);
        let sql = if let Some(lib_id) = filter.library_id {
            let p_lib = b.bind_uuid(lib_id.0);
            format!("SELECT {VIDEO_COLS} FROM video_items WHERE library_id = {p_lib}")
        } else {
            format!("SELECT {VIDEO_COLS} FROM video_items")
        };
        let rows = b.exec_rows(sql, &self.db).await?;
        let items: Vec<VideoItem> = rows
            .iter()
            .map(Self::video_row_to_domain)
            .collect::<DomainResult<_>>()?;
        Ok(filter.apply(items))
    }

    pub(super) async fn list_videos_by_library_impl(
        &self,
        library_id: LibraryId,
    ) -> DomainResult<Vec<VideoItem>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_lib = b.bind_uuid(library_id.0);
        let rows = b
            .exec_rows(
                format!("SELECT {VIDEO_COLS} FROM video_items WHERE library_id = {p_lib}"),
                &self.db,
            )
            .await?;
        rows.iter().map(Self::video_row_to_domain).collect()
    }

    pub(super) async fn list_episodes_by_show_impl(
        &self,
        show_id: ShowId,
    ) -> DomainResult<Vec<VideoItem>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_sid = b.bind_uuid(show_id.0);
        let not_missing = b.not_missing("is_missing");
        let rows = b
            .exec_rows(
                format!(
                    "SELECT {VIDEO_COLS} FROM video_items WHERE show_id = {p_sid} AND {not_missing}"
                ),
                &self.db,
            )
            .await?;
        let mut items: Vec<VideoItem> = rows
            .iter()
            .map(Self::video_row_to_domain)
            .collect::<DomainResult<_>>()?;
        sort_episode_items(&mut items);
        Ok(items)
    }

    pub(super) async fn save_video_impl(&self, v: &VideoItem) -> DomainResult<()> {
        let mut probe = SqlBuilder::new(&self.db);
        let pid = probe.bind_uuid(v.id.0);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM video_items WHERE id = {pid} LIMIT 1"),
                &self.db,
            )
            .await?
            .is_some();

        let show_uuid = v.show_id.map(|s| s.0);
        let season_i64 = v.season_number.map(i64::from);
        let ep_i64 = v.episode_number.map(i64::from);
        let year_i64 = v.year.map(i64::from);
        let size_i64 = i64::try_from(v.file_size).unwrap_or(i64::MAX);
        let dur_i64 = i64::from(v.duration_secs);
        let br_i64 = v.bit_rate_kbps.map(i64::from);
        let w_i64 = v.width.map(i64::from);
        let h_i64 = v.height.map(i64::from);

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_lib = b.bind_uuid(v.library_id.0);
            let p_show = b.bind_opt_uuid(show_uuid);
            let p_stitle = b.bind_opt_str(v.show_title.as_deref());
            let p_season = b.bind_opt_i64(season_i64);
            let p_ep = b.bind_opt_i64(ep_i64);
            let p_title = b.bind_str(&v.title);
            let p_orig = b.bind_opt_str(v.original_title.as_deref());
            let p_summary = b.bind_str(&v.summary);
            let p_year = b.bind_opt_i64(year_i64);
            let p_rating = b.bind_opt_f64(v.rating);
            let p_studio = b.bind_opt_str(v.studio.as_deref());
            let p_prem = b.bind_opt_str(v.premiered.as_deref());
            let p_cr = b.bind_opt_str(v.content_rating.as_deref());
            let p_genres = b.bind_json(&v.genres)?;
            let p_tags = b.bind_json(&v.tags)?;
            let p_container = b.bind_str(v.container.as_ref());
            let p_size = b.bind_i64(size_i64);
            let p_hash = b.bind_str(&v.file_hash);
            let p_dur = b.bind_i64(dur_i64);
            let p_br = b.bind_opt_i64(br_i64);
            let p_w = b.bind_opt_i64(w_i64);
            let p_h = b.bind_opt_i64(h_i64);
            let p_vcodec = b.bind_opt_str(v.video_codec.as_deref());
            let p_audio = b.bind_json(&v.audio_streams)?;
            let p_subs = b.bind_json(&v.subtitle_streams)?;
            let p_poster = b.bind_opt_str(v.poster_key.as_deref());
            let p_source = b.bind_json(&v.source)?;
            let p_missing = b.bind_bool(v.is_missing);
            let p_updated = b.bind_timestamp(v.updated_at);
            let p_id = b.bind_uuid(v.id.0);
            let sql = format!(
                "UPDATE video_items SET \
                 library_id = {p_lib}, show_id = {p_show}, show_title = {p_stitle}, \
                 season_number = {p_season}, episode_number = {p_ep}, title = {p_title}, \
                 original_title = {p_orig}, summary = {p_summary}, year = {p_year}, \
                 rating = {p_rating}, studio = {p_studio}, premiered = {p_prem}, \
                 content_rating = {p_cr}, genres = {p_genres}, tags = {p_tags}, \
                 container = {p_container}, file_size = {p_size}, file_hash = {p_hash}, \
                 duration_secs = {p_dur}, bit_rate_kbps = {p_br}, width = {p_w}, \
                 height = {p_h}, video_codec = {p_vcodec}, audio_streams = {p_audio}, \
                 subtitle_streams = {p_subs}, poster_key = {p_poster}, source = {p_source}, \
                 is_missing = {p_missing}, updated_at = {p_updated} \
                 WHERE id = {p_id}"
            );
            b.exec_stmt(sql, &self.db).await?;
        } else {
            let p_id = b.bind_uuid(v.id.0);
            let p_lib = b.bind_uuid(v.library_id.0);
            let p_show = b.bind_opt_uuid(show_uuid);
            let p_stitle = b.bind_opt_str(v.show_title.as_deref());
            let p_season = b.bind_opt_i64(season_i64);
            let p_ep = b.bind_opt_i64(ep_i64);
            let p_title = b.bind_str(&v.title);
            let p_orig = b.bind_opt_str(v.original_title.as_deref());
            let p_summary = b.bind_str(&v.summary);
            let p_year = b.bind_opt_i64(year_i64);
            let p_rating = b.bind_opt_f64(v.rating);
            let p_studio = b.bind_opt_str(v.studio.as_deref());
            let p_prem = b.bind_opt_str(v.premiered.as_deref());
            let p_cr = b.bind_opt_str(v.content_rating.as_deref());
            let p_genres = b.bind_json(&v.genres)?;
            let p_tags = b.bind_json(&v.tags)?;
            let p_container = b.bind_str(v.container.as_ref());
            let p_size = b.bind_i64(size_i64);
            let p_hash = b.bind_str(&v.file_hash);
            let p_dur = b.bind_i64(dur_i64);
            let p_br = b.bind_opt_i64(br_i64);
            let p_w = b.bind_opt_i64(w_i64);
            let p_h = b.bind_opt_i64(h_i64);
            let p_vcodec = b.bind_opt_str(v.video_codec.as_deref());
            let p_audio = b.bind_json(&v.audio_streams)?;
            let p_subs = b.bind_json(&v.subtitle_streams)?;
            let p_poster = b.bind_opt_str(v.poster_key.as_deref());
            let p_source = b.bind_json(&v.source)?;
            let p_missing = b.bind_bool(v.is_missing);
            let p_created = b.bind_timestamp(v.created_at);
            let p_updated = b.bind_timestamp(v.updated_at);
            let sql = format!(
                "INSERT INTO video_items ({VIDEO_COLS}) VALUES (\
                 {p_id}, {p_lib}, {p_show}, {p_stitle}, {p_season}, {p_ep}, \
                 {p_title}, {p_orig}, {p_summary}, {p_year}, {p_rating}, {p_studio}, \
                 {p_prem}, {p_cr}, {p_genres}, {p_tags}, {p_container}, {p_size}, \
                 {p_hash}, {p_dur}, {p_br}, {p_w}, {p_h}, {p_vcodec}, {p_audio}, \
                 {p_subs}, {p_poster}, {p_source}, {p_missing}, {p_created}, {p_updated})"
            );
            b.exec_stmt(sql, &self.db).await?;
        }
        Ok(())
    }

    pub(super) async fn delete_video_impl(&self, id: VideoId) -> DomainResult<()> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id.0);
        b.exec_stmt(
            format!("DELETE FROM video_items WHERE id = {p_id}"),
            &self.db,
        )
        .await
    }

    pub(super) async fn delete_videos_by_library_impl(
        &self,
        library_id: LibraryId,
    ) -> DomainResult<()> {
        let mut b = SqlBuilder::new(&self.db);
        let p_lib = b.bind_uuid(library_id.0);
        b.exec_stmt(
            format!("DELETE FROM video_items WHERE library_id = {p_lib}"),
            &self.db,
        )
        .await
    }
}
