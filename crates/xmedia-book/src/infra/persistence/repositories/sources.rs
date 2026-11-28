use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use jiff::Timestamp;
use toasty::Db;
use uuid::Uuid;
use xmedia_core::domain::error::DomainResult;
use xmedia_core::domain::library::MediaKind;
use xmedia_core::infra::persistence::repositories::ToastyUserPluginRepository;
use xmedia_source::crud::{
    CoreUserPluginSourceRepository, SourceMetadataUpdate, SourceRecord, SourceRepository,
};
use xmedia_source::model::SourceRuntimeState;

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

#[async_trait]
impl SourceRepository for ToastyBookSourceRepository {
    async fn list_all(&self) -> DomainResult<Vec<SourceRecord>> {
        self.inner.list_all().await
    }

    async fn list_by_user(&self, user_id: Uuid) -> DomainResult<Vec<SourceRecord>> {
        self.inner.list_by_user(user_id).await
    }

    async fn find_by_id(&self, id: Uuid) -> DomainResult<Option<SourceRecord>> {
        self.inner.find_by_id(id).await
    }

    async fn save(&self, record: &SourceRecord) -> DomainResult<()> {
        self.inner.save(record).await
    }

    async fn update_metadata_if_exists(
        &self,
        id: Uuid,
        patch: SourceMetadataUpdate,
    ) -> DomainResult<Option<SourceRecord>> {
        self.inner.update_metadata_if_exists(id, patch).await
    }

    async fn update_runtime_state(
        &self,
        id: Uuid,
        runtime_state: SourceRuntimeState,
        updated_at: Timestamp,
    ) -> DomainResult<()> {
        self.inner
            .update_runtime_state(id, runtime_state, updated_at)
            .await
    }

    async fn update_test_result(
        &self,
        id: Uuid,
        ok: bool,
        message: String,
        updated_at: Timestamp,
    ) -> DomainResult<()> {
        self.inner
            .update_test_result(id, ok, message, updated_at)
            .await
    }

    async fn update_weight_if_exists(
        &self,
        id: Uuid,
        weight: i64,
        updated_at: Timestamp,
    ) -> DomainResult<Option<SourceRecord>> {
        self.inner
            .update_weight_if_exists(id, weight, updated_at)
            .await
    }

    async fn update_batch_fields_if_exists(
        &self,
        id: Uuid,
        enabled: Option<bool>,
        group_name: Option<String>,
        updated_at: Timestamp,
    ) -> DomainResult<bool> {
        self.inner
            .update_batch_fields_if_exists(id, enabled, group_name, updated_at)
            .await
    }

    async fn delete(&self, id: Uuid) -> DomainResult<()> {
        self.inner.delete(id).await
    }
}
