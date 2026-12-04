use std::collections::HashMap;
use std::path::{Path, PathBuf};

use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::{Library, LibraryId, LibraryKind, MediaKind};
use xmedia_core::domain::user::User;
use xmedia_formats::book::ParsedBookMeta;
use xmedia_formats::book::opf_write::{render_sidecar_opf, replace_opf_metadata_block};
use xmedia_formats::book::sidecar::{
    dir_has_single_book, find_existing_sidecar_opf, is_dedicated_book_dir,
};
use xmedia_scraper::{
    DomainScrapeApplyInput, FillPolicy, ScrapeApplyReport, ScrapeAuditItemDto,
    ScrapeCompletenessDto, ScrapeEntityKind, ScrapeQuery, ScrapeTargetKind, SidecarWriteOutcome,
    image_ext_for_mime, run_sidecar_write_blocking, write_file_atomic,
};

use crate::application::catalog::BookCatalogService;
use crate::application::dto::UpdateMetadataPatch;
use crate::domain::book::{Book, BookFormat, BookId, BookSource};
use crate::domain::repository::BookCollectionQuery;

fn book_to_audit_item(book: &Book, lib: &Library) -> ScrapeAuditItemDto {
    let m = &book.metadata;
    let has_title = !m.title.trim().is_empty();
    let has_creator = !m.authors.is_empty();
    let has_summary = m
        .description
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let has_cover = book.cover_key.is_some();
    let has_year = m
        .published_at
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let has_tags = !m.tags.is_empty();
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
    let parsed_year = m
        .published_at
        .as_deref()
        .and_then(|s| s.get(0..4))
        .and_then(|y| y.parse::<i32>().ok());

    ScrapeAuditItemDto {
        media_kind: MediaKind::Book,
        entity_kind: ScrapeEntityKind::Book,
        entity_id: book.id.0,
        library_id: lib.id.0,
        library_name: lib.name.clone(),
        title: m.title.clone(),
        subtitle: has_creator.then(|| m.authors.join(" / ")),
        year: parsed_year,
        cover_url: book
            .cover_key
            .as_ref()
            .map(|_| format!("/api/v1/book/books/{}/cover", book.id.0)),
        item_count: m.chapter_count,
        suggested_query: ScrapeQuery {
            target: Some(ScrapeTargetKind::Book),
            keyword: m.title.clone(),
            artist_or_author: m.authors.first().cloned(),
            album_or_series: m.series.clone(),
            year: parsed_year,
            isbn: m.isbn.clone(),
            ..Default::default()
        },
        completeness,
        missing_fields,
        write_sidecar_default: lib.settings.write_sidecar_on_scrape,
        updated_at: book.updated_at.to_string(),
    }
}

fn write_book_sidecar_blocking(
    book_path: &Path,
    library_root: Option<&Path>,
    book: &Book,
    cover: Option<&(Vec<u8>, String)>,
) -> SidecarWriteOutcome {
    let mut outcome = SidecarWriteOutcome::default();
    let m = &book.metadata;
    let parsed = ParsedBookMeta {
        title: m.title.clone(),
        authors: m.authors.clone(),
        description: m.description.clone(),
        isbn: m.isbn.clone(),
        language: m.language.clone(),
        publisher: m.publisher.clone(),
        published_at: m.published_at.clone(),
        tags: m.tags.clone(),
        series: m.series.clone(),
        series_index: m.series_index,
        rating: m.rating,
        ..Default::default()
    };

    let target_opf: PathBuf =
        if let Some(existing) = find_existing_sidecar_opf(book_path, library_root) {
            existing
        } else if let Some(parent) = book_path.parent()
            && is_dedicated_book_dir(parent, library_root)
        {
            parent.join("metadata.opf")
        } else {
            book_path.with_extension("opf")
        };

    let opf_xml = if target_opf.is_file() {
        match std::fs::read_to_string(&target_opf) {
            Ok(existing) => replace_opf_metadata_block(&existing, &parsed, None, "bookid", "2.0"),
            Err(_) => render_sidecar_opf(&parsed),
        }
    } else {
        render_sidecar_opf(&parsed)
    };
    match write_file_atomic(&target_opf, opf_xml.as_bytes()) {
        Ok(()) => outcome.written_paths.push(target_opf),
        Err(msg) => outcome.warnings.push(msg),
    }

    if let Some((bytes, mime)) = cover
        && !bytes.is_empty()
    {
        let ext = image_ext_for_mime(mime);
        let cover_path = if let Some(parent) = book_path.parent()
            && library_root != Some(parent)
            && dir_has_single_book(parent)
        {
            parent.join(format!("cover.{ext}"))
        } else {
            let stem = book_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("book");
            book_path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(format!("{stem}.{ext}"))
        };
        match write_file_atomic(&cover_path, bytes) {
            Ok(()) => outcome.written_paths.push(cover_path),
            Err(msg) => outcome.warnings.push(msg),
        }
    }

    // For EPUB files, also attempt non-destructive OPF update inside the EPUB archive; report failure cleanly.
    if book.format == BookFormat::Epub {
        match xmedia_formats::book::epub_write::update_epub_opf_in_place(book_path, &parsed) {
            Ok(()) => outcome.written_paths.push(book_path.to_path_buf()),
            Err(err) => outcome
                .warnings
                .push(format!("EPUB 内嵌 OPF 更新跳过: {err}")),
        }
    }

    outcome
}

impl BookCatalogService {
    /// Pure-DB zero-disk-IO completeness audit of books across all (or one) book libraries.
    pub async fn audit_scrape_candidates(
        &self,
        library_id: Option<LibraryId>,
    ) -> DomainResult<Vec<ScrapeAuditItemDto>> {
        let libs = match library_id {
            Some(id) => self
                .libraries()
                .find_by_id(id)
                .await?
                .into_iter()
                .filter(|l| l.media_kind == MediaKind::Book)
                .collect(),
            None => self.libraries().list(Some(MediaKind::Book)).await?,
        };
        let lib_map: HashMap<LibraryId, Library> = libs.into_iter().map(|l| (l.id, l)).collect();
        let mut out = Vec::new();
        for (lid, lib) in &lib_map {
            for book in self
                .books_repo()
                .query(BookCollectionQuery::Library(*lid))
                .await?
            {
                if !book.is_missing && !matches!(book.source, BookSource::OnlineTracked { .. }) {
                    out.push(book_to_audit_item(&book, lib));
                }
            }
        }
        Ok(out)
    }

    pub async fn resolve_scrape_query(
        &self,
        book_id: Uuid,
    ) -> DomainResult<(Library, ScrapeQuery)> {
        let book = self
            .books_repo()
            .query(BookCollectionQuery::Id(BookId(book_id)))
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| DomainError::NotFound("book not found".into()))?;
        let lib = self
            .libraries()
            .find_by_id(book.library_id)
            .await?
            .ok_or_else(|| DomainError::NotFound("library not found".into()))?;
        let item = book_to_audit_item(&book, &lib);
        Ok((lib, item.suggested_query))
    }

    pub async fn apply_scraped_metadata(
        &self,
        actor: &User,
        req: DomainScrapeApplyInput,
    ) -> DomainResult<ScrapeApplyReport> {
        actor.ensure_admin()?;
        let book_id = BookId(req.entity_id);
        let existing = self
            .books_repo()
            .query(BookCollectionQuery::Id(book_id))
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| DomainError::NotFound("book not found".into()))?;
        let lib = self
            .libraries()
            .find_by_id(existing.library_id)
            .await?
            .ok_or_else(|| DomainError::NotFound("library not found".into()))?;

        let meta = &req.metadata;
        let cur = &existing.metadata;
        let policy = FillPolicy::new(req.only_fill_missing, &req.locked_fields);

        let published_incoming = meta
            .published_date
            .clone()
            .or_else(|| meta.year.filter(|&y| y > 0).map(|y| y.to_string()));
        let merged_tags: Vec<String> = meta
            .genres
            .iter()
            .chain(meta.tags.iter())
            .cloned()
            .collect();

        let patch = UpdateMetadataPatch {
            title: policy.pick_str("title", !cur.title.trim().is_empty(), meta.title.as_deref()),
            authors: policy.pick_vec("creators", !cur.authors.is_empty(), &meta.creators),
            description: policy.pick_str(
                "summary",
                cur.description
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty()),
                meta.summary.as_deref(),
            ),
            isbn: policy.pick_str(
                "isbn",
                cur.isbn.as_deref().is_some_and(|s| !s.trim().is_empty()),
                meta.isbn.as_deref(),
            ),
            language: policy.pick_str(
                "language",
                cur.language
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty()),
                meta.language.as_deref(),
            ),
            publisher: policy.pick_str(
                "publisher",
                cur.publisher
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty()),
                meta.publisher_or_studio.as_deref(),
            ),
            published_at: policy.pick_str(
                "year",
                cur.published_at
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty()),
                published_incoming.as_deref(),
            ),
            tags: policy.pick_vec("tags", !cur.tags.is_empty(), &merged_tags),
            series: policy.pick_str(
                "series",
                cur.series.as_deref().is_some_and(|s| !s.trim().is_empty()),
                meta.series_or_album.as_deref(),
            ),
            series_index: None,
            rating: policy.pick_opt(
                "rating",
                cur.rating.is_some(),
                meta.rating.map(|r| (r as f64).clamp(0.0, 10.0)),
            ),
        };

        let _ = self.update_metadata(actor, book_id, patch).await?;

        let mut cover_updated = false;
        let should_apply_cover =
            policy.should_apply_cover(req.apply_cover, existing.cover_key.is_some());
        if should_apply_cover
            && let Some((ref bytes, ref mime)) = req.cover_bytes
            && !bytes.is_empty()
        {
            let _ = self
                .replace_cover(actor, book_id, bytes.clone().into(), mime.clone())
                .await?;
            cover_updated = true;
        }

        let updated = self
            .books_repo()
            .query(BookCollectionQuery::Id(book_id))
            .await?
            .into_iter()
            .next()
            .unwrap_or(existing);

        let write_sidecar = req
            .write_sidecar
            .unwrap_or(lib.settings.write_sidecar_on_scrape);
        let (sidecar_written, sidecar_warning, written_paths) = if write_sidecar
            && let Ok(Some(book_path)) = self.storage_port().resolve_book_fs_path(&lib, &updated)
        {
            let lib_root = match &lib.kind {
                LibraryKind::LocalMount { root_path } => Some(PathBuf::from(root_path)),
                LibraryKind::Managed => None,
            };
            let book_clone = updated.clone();
            let cover_clone = should_apply_cover
                .then(|| req.cover_bytes.clone())
                .flatten();
            run_sidecar_write_blocking(move || {
                write_book_sidecar_blocking(
                    &book_path,
                    lib_root.as_deref(),
                    &book_clone,
                    cover_clone.as_ref(),
                )
            })
            .await
        } else {
            (false, None, Vec::new())
        };

        Ok(ScrapeApplyReport {
            media_kind: MediaKind::Book,
            entity_kind: ScrapeEntityKind::Book,
            entity_id: updated.id.0,
            title: updated.metadata.title,
            db_updated: true,
            cover_updated,
            sidecar_written,
            sidecar_warning,
            written_paths,
        })
    }
}
