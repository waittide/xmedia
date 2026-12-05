use std::sync::Arc;

use toasty::Db;
use xmedia_core::domain::library::MediaKind;
use xmedia_core::infra::persistence::repositories::ToastyUserPluginRepository;
use xmedia_source::crud::CoreUserPluginSourceRepository;

#[derive(Clone)]
pub struct ToastyComicSourceRepository {
    inner: CoreUserPluginSourceRepository,
}

impl ToastyComicSourceRepository {
    pub fn new(db: Db) -> Self {
        let plugins = Arc::new(ToastyUserPluginRepository::new(db));
        Self {
            inner: CoreUserPluginSourceRepository::new(plugins, MediaKind::Comic),
        }
    }
}

xmedia_source::delegate_source_repository!(ToastyComicSourceRepository);
