use std::sync::Arc;

use xmedia_core::domain::library::MediaKind;
use xmedia_core::infra::persistence::Db;
use xmedia_core::infra::persistence::repositories::SqlxUserPluginRepository;
use xmedia_source::crud::CoreUserPluginSourceRepository;

#[derive(Clone)]
pub struct SqlxVideoSourceRepository {
    inner: CoreUserPluginSourceRepository,
}

impl SqlxVideoSourceRepository {
    pub fn new(db: Db) -> Self {
        let plugins = Arc::new(SqlxUserPluginRepository::new(db));
        Self {
            inner: CoreUserPluginSourceRepository::new(plugins, MediaKind::Video),
        }
    }
}

xmedia_source::delegate_source_repository!(SqlxVideoSourceRepository);
