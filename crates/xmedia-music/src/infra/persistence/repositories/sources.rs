use std::sync::Arc;

use toasty::Db;
use xmedia_core::domain::library::MediaKind;
use xmedia_core::infra::persistence::repositories::ToastyUserPluginRepository;
use xmedia_source::crud::CoreUserPluginSourceRepository;

#[derive(Clone)]
pub struct ToastyMusicSourceRepository {
    inner: CoreUserPluginSourceRepository,
}

impl ToastyMusicSourceRepository {
    pub fn new(db: Db) -> Self {
        let plugins = Arc::new(ToastyUserPluginRepository::new(db));
        Self {
            inner: CoreUserPluginSourceRepository::new(plugins, MediaKind::Music),
        }
    }
}

xmedia_source::delegate_source_repository!(ToastyMusicSourceRepository);
