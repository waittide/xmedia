use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::MediaKind;

use super::{ScrapeApplyService, ScraperCatalogService};
use crate::application::ports::ArtworkIo;
use crate::application::workbench::WorkspaceArtworkOutput;
use crate::domain::media::MediaFileDetail;
use crate::domain::workspace::RootId;

impl ScraperCatalogService {
    pub async fn proxy_image(&self, raw_url: &str) -> DomainResult<(Vec<u8>, String)> {
        let cfg = self.settings.get_raw().await?.to_scraper_settings();
        self.engine.proxy_image(&cfg, raw_url).await
    }
}

impl ScrapeApplyService {
    pub(super) async fn write_file_artwork(
        &self,
        root_id: RootId,
        rel_path: &str,
        preferred_kind: Option<MediaKind>,
        slot: &str,
        bytes: &[u8],
        mime_type: &str,
    ) -> DomainResult<MediaFileDetail> {
        match self
            .workspace
            .artwork(
                root_id,
                rel_path,
                preferred_kind,
                ArtworkIo::Write {
                    slot,
                    bytes,
                    mime_type,
                },
            )
            .await?
        {
            WorkspaceArtworkOutput::Written(detail) => Ok(*detail),
            WorkspaceArtworkOutput::Read(_) => {
                Err(DomainError::Storage("unexpected artwork output".into()))
            }
        }
    }

    pub async fn apply_remote_artwork(
        &self,
        root_id: RootId,
        rel_path: &str,
        raw_url: &str,
        slot: &str,
        preferred_kind: Option<MediaKind>,
    ) -> DomainResult<MediaFileDetail> {
        let creds = self.settings.get_raw().await?.credentials;
        let (bytes, mime) = self
            .transport
            .download_artwork(&creds, raw_url, false)
            .await?;
        self.write_file_artwork(root_id, rel_path, preferred_kind, slot, &bytes, &mime)
            .await
    }
}
