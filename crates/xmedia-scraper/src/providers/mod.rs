pub mod artwork_downloader;
pub mod http_client;

use std::sync::Arc;

use crate::builtin::build_builtin_js_providers;
use crate::ports::ScraperProviderPort;

/// Builds the default registry of QuickJS-backed `ScraperProviderPort` implementations.
pub fn build_default_scraper_providers() -> Vec<Arc<dyn ScraperProviderPort>> {
    build_builtin_js_providers()
}

#[cfg(test)]
mod tests;
