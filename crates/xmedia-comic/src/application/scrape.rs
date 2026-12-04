use std::collections::HashMap;
use std::path::{Path, PathBuf};

use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::{Library, LibraryId, MediaKind};
use xmedia_core::domain::user::User;
use xmedia_formats::comic::comicinfo::{ComicInfoMeta, render_comic_info_xml_preserving};
use xmedia_scraper::{
    DomainScrapeApplyInput, FillPolicy, ScrapeApplyReport, ScrapeAuditItemDto,
    ScrapeCompletenessDto, ScrapeEntityKind, ScrapeQuery, ScrapeTargetKind, SidecarWriteOutcome,
    image_ext_for_mime, run_sidecar_write_blocking, write_file_atomic,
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
    let (completeness, missing_fields) = ScrapeCompletenessDto::evaluate(
        has_title,
        has_creator,
        has_summary,
        has_cover,
        has_year,
        has_tags,
        true,
        true,
        false,
    );
    let subtitle = if !series.writers.is_empty() {
        Some(series.writers.join(" / "))
    } else if !series.pencillers.is_empty() {
        Some(series.pencillers.join(" / "))
    } else {
        None
    };

    ScrapeAuditItemDto {
        media_kind: MediaKind::Comic,
        entity_kind: ScrapeEntityKind::ComicSeries,
        entity_id: series.id.0,
        library_id: lib.id.0,
        library_name: lib.name.clone(),
        title: series.title.clone(),
        subtitle,
        year: series.year,
        cover_url: series
            .cover_path
            .as_ref()
            .map(|_| format!("/api/v1/comic/series/{}/cover", series.id.0)),
        item_count: Some(series.chapter_count),
        suggested_query: ScrapeQuery {
            target: Some(ScrapeTargetKind::Comic),
            keyword: series.title.clone(),
            artist_or_author: series
                .writers
                .first()
                .or_else(|| series.pencillers.first())
                .cloned(),
            year: series.year,
            ..Default::default()
        },
        completeness,
        missing_fields,
        write_sidecar_default: lib.settings.write_sidecar_on_scrape,
        updated_at: series.updated_at.to_string(),
    }
}

fn write_comic_series_sidecar_blocking(
    source_dir: &Path,
    series: &Series,
    cover: Option<&(Vec<u8>, String)>,
) -> SidecarWriteOutcome {
    let mut outcome = SidecarWriteOutcome::default();
    if !source_dir.is_dir() {
        outcome
            .warnings
            .push(format!("漫画目录不可访问: '{}'", source_dir.display()));
        return outcome;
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
    match write_file_atomic(&ci_path, xml.as_bytes()) {
        Ok(()) => outcome.written_paths.push(ci_path),
        Err(msg) => outcome.warnings.push(msg),
    }

    if let Some((bytes, mime)) = cover
        && !bytes.is_empty()
    {
        let ext = image_ext_for_mime(mime);
        let cover_path = source_dir.join(format!("cover.{ext}"));
        match write_file_atomic(&cover_path, bytes) {
            Ok(()) => outcome.written_paths.push(cover_path),
            Err(msg) => outcome.warnings.push(msg),
        }
    }
    outcome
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
            for series in self.series_repo().query(SeriesQuery::Library(*lid)).await? {
                if series.source.online_tracking().is_none() {
                    out.push(series_to_audit_item(&series, lib));
                }
            }
        }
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
            .ok_or_else(|| DomainError::NotFound("comic series not found".into()))?;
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
        let policy = FillPolicy::new(req.only_fill_missing, &req.locked_fields);

        let title = policy.pick_str(
            "title",
            !existing.title.trim().is_empty(),
            meta.title.as_deref(),
        );
        let alt_titles = policy
            .pick_str(
                "original_title",
                !existing.alt_titles.is_empty(),
                meta.original_title.as_deref(),
            )
            .filter(|s| Some(s.as_str()) != title.as_deref())
            .map(|s| vec![s]);

        let patch = SeriesMetadataPatch {
            title,
            alt_titles,
            summary: policy.pick_str(
                "summary",
                !existing.summary.trim().is_empty(),
                meta.summary.as_deref(),
            ),
            writers: policy.pick_vec("creators", !existing.writers.is_empty(), &meta.creators),
            pencillers: policy.pick_vec(
                "creators",
                !existing.pencillers.is_empty(),
                &meta.illustrators_or_directors,
            ),
            publisher: policy
                .pick_str(
                    "publisher",
                    existing.publisher.is_some(),
                    meta.publisher_or_studio.as_deref(),
                )
                .map(Some),
            genres: policy.pick_vec("tags", !existing.genres.is_empty(), &meta.genres),
            tags: policy.pick_vec("tags", !existing.tags.is_empty(), &meta.tags),
            year: policy
                .pick_opt(
                    "year",
                    existing.year.is_some(),
                    meta.year.filter(|&y| y > 0),
                )
                .map(Some),
            language: policy
                .pick_str(
                    "language",
                    existing.language.is_some(),
                    meta.language.as_deref(),
                )
                .map(Some),
            ..Default::default()
        };

        let _ = self.update_series_metadata(actor, series_id, patch).await?;

        let mut cover_updated = false;
        let should_apply_cover =
            policy.should_apply_cover(req.apply_cover, existing.cover_path.is_some());
        if should_apply_cover
            && let Some((ref bytes, _)) = req.cover_bytes
            && !bytes.is_empty()
        {
            let _ = self.update_series_cover(actor, series_id, bytes).await?;
            cover_updated = true;
        }

        let updated = self
            .series_repo()
            .query(SeriesQuery::Id(series_id))
            .await?
            .into_iter()
            .next()
            .unwrap_or(existing);

        let write_sidecar = req
            .write_sidecar
            .unwrap_or(lib.settings.write_sidecar_on_scrape);
        let (sidecar_written, sidecar_warning, written_paths) =
            if write_sidecar && let SeriesSource::Local { ref source_dir } = updated.source {
                let dir = PathBuf::from(source_dir);
                let s_clone = updated.clone();
                let cover_clone = should_apply_cover
                    .then(|| req.cover_bytes.clone())
                    .flatten();
                run_sidecar_write_blocking(move || {
                    write_comic_series_sidecar_blocking(&dir, &s_clone, cover_clone.as_ref())
                })
                .await
            } else {
                (false, None, Vec::new())
            };

        Ok(ScrapeApplyReport {
            media_kind: MediaKind::Comic,
            entity_kind: ScrapeEntityKind::ComicSeries,
            entity_id: updated.id.0,
            title: updated.title,
            db_updated: true,
            cover_updated,
            sidecar_written,
            sidecar_warning,
            written_paths,
        })
    }
}
