use std::path::PathBuf;
use std::sync::Arc;

use xmedia_core::Db;
use xmedia_core::domain::library::MediaKind;
use xmedia_core::infra::persistence::repositories::SqlxUserPluginRepository;
use xmedia_source::crud::CoreUserPluginSourceRepository;

#[derive(Clone)]
pub struct SqlxBookSourceRepository {
    inner: CoreUserPluginSourceRepository,
}

impl SqlxBookSourceRepository {
    pub fn new(db: Db) -> Self {
        let plugins = Arc::new(SqlxUserPluginRepository::new(db));
        Self {
            inner: CoreUserPluginSourceRepository::new(plugins, MediaKind::Book),
        }
    }

    pub fn with_cache_dir(db: Db, cache_dir: PathBuf) -> Self {
        let plugins = Arc::new(SqlxUserPluginRepository::with_book_cache_dir(db, cache_dir));
        Self {
            inner: CoreUserPluginSourceRepository::new(plugins, MediaKind::Book),
        }
    }
}

xmedia_source::delegate_source_repository!(SqlxBookSourceRepository);
