use std::collections::HashMap;
use std::path::{Path, PathBuf};

use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::{Library, LibraryId, MediaKind};
use xmedia_core::domain::user::User;
use xmedia_formats::comic::comicinfo::{ComicInfoMeta, render_comic_info_xml_preserving};
use xmedia_scraper::{
    DomainScrapeApplyInput, ScrapeApplyReport, ScrapeAuditItemDto, ScrapeCompletenessDto,
    ScrapeEntityKind, ScrapeQuery, ScrapeTargetKind, image_ext_for_mime, write_file_atomic,
};

use crate::application::catalog::ComicCatalogService;
use crate::domain::id::SeriesId;
use crate::domain::repository::SeriesQuery;
use crate::domain::series::{Series, SeriesMetadataPatch, SeriesSource};

fn series_to_audit_item(series: &Series, lib: &Library) -> ScrapeAuditItemDto {
    let has_title = !series.title.trim().is_empty();
    let has_creator = !series.writers.is_empty() || !series.pencillers.is_empty();
    let has_summary = !series.summary.trim().is_empty();
    let has_cover = series.cover_path.is_some();
    let has_year = series.year.is_some();
    let has_tags = !series.genres.is_empty() || !series.tags.is_empty();

    let mut missing = Vec::new();
    if !has_cover {
        missing.push("cover".into());
    }
    if !has_summary {
        missing.push("summary".into());
    }
    if !has_creator {
        missing.push("creator".into());
    }
    if !has_year {
        missing.push("year".into());
    }
    if !has_tags {
        missing.push("tags".into());
    }

    let is_complete = has_title && has_creator && has_summary && has_cover;
    let subtitle = if !series.writers.is_empty() {
        Some(series.writers.join(" / "))
    } else if !series.pencillers.is_empty() {
        Some(series.pencillers.join(" / "))
    } else {
        None
    };

    let suggested_query = ScrapeQuery {
        target: Some(ScrapeTargetKind::Comic),
        keyword: series.title.clone(),
        artist_or_author: series
            .writers
            .first()
            .or_else(|| series.pencillers.first())
            .cloned(),
        year: series.year,
        ..Default::default()
    };

    ScrapeAuditItemDto {
        media_kind: MediaKind::Comic,
        entity_kind: ScrapeEntityKind::ComicSeries,
        entity_id: series.id.0,
        library_id: lib.id,
        library_name: lib.name.clone(),
        title: series.title.clone(),
        subtitle,
        year: series.year,
        cover_url: series
            .cover_path
            .as_ref()
            .map(|_| format!("/api/v1/comic/series/{}/cover", series.id.0)),
        item_count: Some(series.chapter_count),
        suggested_query,
        completeness: ScrapeCompletenessDto {
            has_title,
            has_creator,
            has_summary,
            has_cover,
            has_year,
            has_tags,
            is_complete,
        },
        missing_fields: missing,
        write_sidecar_default: lib.settings.write_sidecar_on_scrape,
        updated_at: series.updated_at.to_string(),
    }
}

fn write_comic_series_sidecar_blocking(
    source_dir: &Path,
    series: &Series,
    cover: Option<&(Vec<u8>, String)>,
) -> Result<(), String> {
    if !source_dir.is_dir() {
        return Err(format!("漫画目录不可访问: '{}'", source_dir.display()));
    }
    let ci_path = source_dir.join("ComicInfo.xml");
    let existing_bytes = std::fs::read(&ci_path).ok();
    let ci_meta = ComicInfoMeta {
        series: Some(series.title.clone()),
        summary: (!series.summary.trim().is_empty()).then(|| series.summary.clone()),
        writers: series.writers.clone(),
        pencillers: series.pencillers.clone(),
        publisher: series.publisher.clone(),
        genres: series.genres.clone(),
        tags: series.tags.clone(),
        age_rating: series.age_rating.clone(),
        year: series.year,
        language_iso: series.language.clone(),
        reading_direction: Some(series.reading_direction.into()),
        ..Default::default()
    };
    let xml = render_comic_info_xml_preserving(&ci_meta, existing_bytes.as_deref(), None);
    write_file_atomic(&ci_path, xml.as_bytes())?;

    if let Some((bytes, mime)) = cover
        && !bytes.is_empty()
    {
        let ext = image_ext_for_mime(mime);
        let cover_path = source_dir.join(format!("cover.{ext}"));
        write_file_atomic(&cover_path, bytes)?;
    }
    Ok(())
}

impl ComicCatalogService {
    /// Pure-DB zero-disk-IO completeness audit of comic series across all (or one) comic libraries.
    pub async fn audit_scrape_candidates(
        &self,
        library_id: Option<LibraryId>,
    ) -> DomainResult<Vec<ScrapeAuditItemDto>> {
        let libs = match library_id {
            Some(id) => self
                .libraries_repo()
                .find_by_id(id)
                .await?
                .into_iter()
                .filter(|l| l.media_kind == MediaKind::Comic)
                .collect(),
            None => self.libraries_repo().list(Some(MediaKind::Comic)).await?,
        };
        let lib_map: HashMap<LibraryId, Library> = libs.into_iter().map(|l| (l.id, l)).collect();
        let mut out = Vec::new();
        for (lid, lib) in &lib_map {
            let list = self.series_repo().query(SeriesQuery::Library(*lid)).await?;
            for series in list {
                if series.source.online_tracking().is_some() {
                    continue;
                }
                out.push(series_to_audit_item(&series, lib));
            }
        }
        out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(out)
    }

    pub async fn resolve_scrape_query(
        &self,
        series_id: Uuid,
    ) -> DomainResult<(Library, ScrapeQuery)> {
        let series = self
            .series_repo()
            .query(SeriesQuery::Id(SeriesId(series_id)))
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| DomainError::NotFound("series not found".into()))?;
        let lib = self
            .libraries_repo()
            .find_by_id(series.library_id)
            .await?
            .ok_or_else(|| DomainError::NotFound("library not found".into()))?;
        let item = series_to_audit_item(&series, &lib);
        Ok((lib, item.suggested_query))
    }

    pub async fn apply_scraped_metadata(
        &self,
        actor: &User,
        req: DomainScrapeApplyInput,
    ) -> DomainResult<ScrapeApplyReport> {
        actor.ensure_admin()?;
        let series_id = SeriesId(req.entity_id);
        let existing = self
            .series_repo()
            .query(SeriesQuery::Id(series_id))
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| DomainError::NotFound("series not found".into()))?;
        let lib = self
            .libraries_repo()
            .find_by_id(existing.library_id)
            .await?
            .ok_or_else(|| DomainError::NotFound("library not found".into()))?;

        let meta = &req.metadata;
        let fill = req.only_fill_missing;

        let title = if fill && !existing.title.trim().is_empty() {
            None
        } else {
            meta.title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let alt_titles = if fill && !existing.alt_titles.is_empty() {
            None
        } else {
            meta.original_title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && Some(*s) != title.as_deref())
                .map(|s| vec![s.to_owned()])
        };
        let summary = if fill && !existing.summary.trim().is_empty() {
            None
        } else {
            meta.summary
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let writers = if fill && !existing.writers.is_empty() {
            None
        } else if !meta.creators.is_empty() {
            Some(meta.creators.clone())
        } else {
            None
        };
        let pencillers = if fill && !existing.pencillers.is_empty() {
            None
        } else if !meta.illustrators_or_directors.is_empty() {
            Some(meta.illustrators_or_directors.clone())
        } else {
            None
        };
        let publisher = if fill && existing.publisher.is_some() {
            None
        } else {
            meta.publisher_or_studio
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| Some(s.to_owned()))
        };
        let genres = if fill && !existing.genres.is_empty() {
            None
        } else if !meta.genres.is_empty() {
            Some(meta.genres.clone())
        } else {
            None
        };
        let tags = if fill && !existing.tags.is_empty() {
            None
        } else if !meta.tags.is_empty() {
            Some(meta.tags.clone())
        } else {
            None
        };
        let language = if fill && existing.language.is_some() {
            None
        } else {
            meta.language
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| Some(s.to_owned()))
        };
        let year = if fill && existing.year.is_some() {
            None
        } else {
            meta.year.filter(|&y| y > 0).map(Some)
        };

        let patch = SeriesMetadataPatch {
            title,
            alt_titles,
            summary,
            writers,
            pencillers,
            publisher,
            genres,
            tags,
            language,
            year,
            ..Default::default()
        };

        let mut updated = self.update_series_metadata(actor, series_id, patch).await?;

        let mut cover_updated = false;
        let should_apply_cover = req.apply_cover && !(fill && existing.cover_path.is_some());
        if should_apply_cover
            && let Some((ref bytes, _)) = req.cover_bytes
            && !bytes.is_empty()
        {
            updated = self.update_series_cover(actor, series_id, bytes).await?;
            cover_updated = true;
        }

        let write_sidecar = req
            .write_sidecar
            .unwrap_or(lib.settings.write_sidecar_on_scrape);
        let mut sidecar_written = false;
        let mut sidecar_warning = None;

        if write_sidecar
            && let SeriesSource::Local { ref source_dir } = updated.source
            && !source_dir.trim().is_empty()
        {
            let dir_path = PathBuf::from(source_dir);
            let series_clone = updated.clone();
            let cover_clone = if should_apply_cover {
                req.cover_bytes.clone()
            } else {
                None
            };
            match tokio::task::spawn_blocking(move || {
                write_comic_series_sidecar_blocking(&dir_path, &series_clone, cover_clone.as_ref())
            })
            .await
            {
                Ok(Ok(())) => sidecar_written = true,
                Ok(Err(warn_msg)) => sidecar_warning = Some(warn_msg),
                Err(e) => sidecar_warning = Some(format!("ComicInfo 旁车写入异常: {e}")),
            }
        }

        Ok(ScrapeApplyReport {
            media_kind: MediaKind::Comic,
            entity_kind: ScrapeEntityKind::ComicSeries,
            entity_id: updated.id.0,
            title: updated.title,
            db_updated: true,
            cover_updated,
            sidecar_written,
            sidecar_warning,
        })
    }
}
