use std::path::PathBuf;
use std::sync::Arc;

use toasty::Db;
use xmedia_core::domain::library::MediaKind;
use xmedia_core::infra::persistence::repositories::ToastyUserPluginRepository;
use xmedia_source::crud::CoreUserPluginSourceRepository;

#[derive(Clone)]
pub struct ToastyBookSourceRepository {
    inner: CoreUserPluginSourceRepository,
}

impl ToastyBookSourceRepository {
    pub fn new(db: Db) -> Self {
        let plugins = Arc::new(ToastyUserPluginRepository::new(db));
        Self {
            inner: CoreUserPluginSourceRepository::new(plugins, MediaKind::Book),
        }
    }

    pub fn with_cache_dir(db: Db, cache_dir: PathBuf) -> Self {
        let plugins = Arc::new(ToastyUserPluginRepository::with_book_cache_dir(
            db, cache_dir,
        ));
        Self {
            inner: CoreUserPluginSourceRepository::new(plugins, MediaKind::Book),
        }
    }
}

xmedia_source::delegate_source_repository!(ToastyBookSourceRepository);
