use std::sync::Arc;

use xmedia_core::Db;
use xmedia_core::domain::library::MediaKind;
use xmedia_core::infra::persistence::repositories::SqlxUserPluginRepository;
use xmedia_source::crud::CoreUserPluginSourceRepository;

#[derive(Clone)]
pub struct SqlxMusicSourceRepository {
    inner: CoreUserPluginSourceRepository,
}

impl SqlxMusicSourceRepository {
    pub fn new(db: Db) -> Self {
        let plugins = Arc::new(SqlxUserPluginRepository::new(db));
        Self {
            inner: CoreUserPluginSourceRepository::new(plugins, MediaKind::Music),
        }
    }
}

xmedia_source::delegate_source_repository!(SqlxMusicSourceRepository);
