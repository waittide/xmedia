use xmedia_core::domain::error::DomainResult;
use xmedia_core::domain::library::MediaKind;
#[cfg(test)]
pub(super) use xmedia_scraper::select_best_provider_candidate;

use super::mapping::{
    build_auto_query_from_detail, compute_scrape_confidence, filter_scraped_metadata_by_groups,
};
use super::{
    ApplyScrapeInput, AutoScrapeMatchMode, AutoScrapeOptions, AutoScrapeResultDto,
    DryRunScrapeItemDto, ScrapeApplyService, ScraperCatalogService,
};
use crate::domain::scraper::{
    AggregateScrapeResponse, ProviderStatusDto, ScrapeCandidate, ScrapeQuery, ScrapeTargetKind,
    ScrapedMetadata,
};
use crate::domain::workspace::RootId;

impl ScraperCatalogService {
    pub async fn list_providers(
        &self,
        target_filter: Option<ScrapeTargetKind>,
        domain_hint: Option<MediaKind>,
    ) -> DomainResult<Vec<ProviderStatusDto>> {
        let cfg = self.settings.get_raw().await?.to_scraper_settings();
        Ok(self.engine.list_providers(&cfg, target_filter, domain_hint))
    }

    pub async fn search(&self, query: ScrapeQuery) -> DomainResult<Vec<ScrapeCandidate>> {
        let cfg = self.settings.get_raw().await?.to_scraper_settings();
        self.engine.search(&cfg, query).await
    }

    pub async fn aggregate(&self, query: ScrapeQuery) -> DomainResult<AggregateScrapeResponse> {
        let cfg = self.settings.get_raw().await?.to_scraper_settings();
        self.engine.aggregate(&cfg, query).await
    }

    pub async fn fetch_detail(
        &self,
        provider_id: &str,
        external_id: &str,
        target: ScrapeTargetKind,
        locale: Option<&str>,
    ) -> DomainResult<ScrapedMetadata> {
        let cfg = self.settings.get_raw().await?.to_scraper_settings();
        self.engine
            .fetch_detail(&cfg, provider_id, external_id, target, locale)
            .await
    }
}

impl ScrapeApplyService {
    pub async fn dry_run(
        &self,
        root_id: RootId,
        rel_paths: Vec<String>,
        locale: Option<String>,
    ) -> DomainResult<Vec<DryRunScrapeItemDto>> {
        let mut results = Vec::with_capacity(rel_paths.len());
        for rel_path in rel_paths {
            let detail = match self.workspace.inspect(root_id, &rel_path, None).await {
                Ok(d) => d,
                Err(e) => {
                    results.push(DryRunScrapeItemDto {
                        rel_path,
                        display_title: String::new(),
                        query_keyword: String::new(),
                        matched: false,
                        matched_title: None,
                        matched_creator: None,
                        matched_year: None,
                        matched_provider: None,
                        confidence: 0,
                        low_confidence: true,
                        error: Some(e.to_string()),
                    });
                    continue;
                }
            };
            let mut query = build_auto_query_from_detail(&detail);
            if locale.is_some() {
                query.locale = locale.clone();
            }
            let kw = query.keyword.clone();
            match self.catalog.aggregate(query.clone()).await {
                Ok(agg) => {
                    let confidence = compute_scrape_confidence(&query, &agg);
                    let meta = agg.merged.metadata;
                    let matched = meta.title.is_some();
                    let matched_provider = agg
                        .merged
                        .field_sources
                        .get("title")
                        .map(|b| b.provider_name.clone())
                        .or_else(|| agg.provider_order.first().map(|p| p.name.clone()));
                    results.push(DryRunScrapeItemDto {
                        rel_path,
                        display_title: detail.entry.display_title,
                        query_keyword: kw,
                        matched,
                        matched_title: meta.title,
                        matched_creator: meta.creators.first().cloned(),
                        matched_year: meta.year,
                        matched_provider,
                        confidence,
                        low_confidence: !matched || confidence < 65,
                        error: None,
                    });
                }
                Err(e) => {
                    results.push(DryRunScrapeItemDto {
                        rel_path,
                        display_title: detail.entry.display_title,
                        query_keyword: kw,
                        matched: false,
                        matched_title: None,
                        matched_creator: None,
                        matched_year: None,
                        matched_provider: None,
                        confidence: 0,
                        low_confidence: true,
                        error: Some(e.to_string()),
                    });
                }
            }
        }
        Ok(results)
    }

    pub async fn auto_scrape(
        &self,
        root_id: RootId,
        rel_path: &str,
        media_kind: MediaKind,
        opts: AutoScrapeOptions,
    ) -> DomainResult<AutoScrapeResultDto> {
        let local_detail = self
            .workspace
            .inspect(root_id, rel_path, Some(media_kind))
            .await?;
        let mut query = build_auto_query_from_detail(&local_detail);
        if !opts.providers.is_empty() {
            query.providers = opts.providers.clone();
        }
        if query.keyword.trim().is_empty() && query.isbn.as_deref().unwrap_or("").trim().is_empty()
        {
            return Ok(AutoScrapeResultDto {
                matched: false,
                confidence: 0,
                detail: local_detail,
            });
        }

        let agg = self.catalog.aggregate(query.clone()).await?;
        let confidence = compute_scrape_confidence(&query, &agg);
        let has_hit = agg
            .merged
            .metadata
            .title
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            || agg.merged.metadata.cover_url.is_some()
            || agg.merged.metadata.synced_lyrics.is_some()
            || agg.merged.metadata.plain_lyrics.is_some()
            || agg.merged.metadata.summary.is_some();

        let passes_mode = match opts.match_mode {
            AutoScrapeMatchMode::Strict => has_hit && confidence >= 70,
            AutoScrapeMatchMode::Standard => has_hit && confidence >= 45,
            AutoScrapeMatchMode::Loose => has_hit,
        };

        if !passes_mode {
            return Ok(AutoScrapeResultDto {
                matched: false,
                confidence,
                detail: local_detail,
            });
        }

        let filtered_meta =
            filter_scraped_metadata_by_groups(agg.merged.metadata, &opts.field_groups);

        let updated = self
            .apply(ApplyScrapeInput {
                root_id,
                rel_path: rel_path.to_string(),
                media_kind,
                scraped: filtered_meta,
                apply_cover: opts.apply_cover,
                write_sidecar_lrc: opts.write_sidecar_lrc,
                organize_by_template: Some(opts.organize_by_template),
                only_fill_missing: opts.only_fill_missing,
                write_album_cover: false,
            })
            .await?;

        Ok(AutoScrapeResultDto {
            matched: true,
            confidence,
            detail: updated,
        })
    }
}
