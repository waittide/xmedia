pub mod shows;
pub mod sources;
pub mod videos;
pub mod watch;

use xmedia_core::infra::persistence::Db;

pub use sources::SqlxVideoSourceRepository;
pub use watch::SqlxVideoWatchRepository;

#[derive(Clone)]
pub struct SqlxVideoCatalogRepository {
    pub(super) db: Db,
}

impl SqlxVideoCatalogRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }
}
