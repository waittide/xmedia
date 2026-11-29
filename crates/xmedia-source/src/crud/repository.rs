use std::sync::Arc;

use async_trait::async_trait;
use jiff::Timestamp;
use uuid::Uuid;
use xmedia_core::domain::error::DomainResult;
use xmedia_core::domain::library::MediaKind;
use xmedia_core::domain::repository::{UserPluginRepository, UserPluginRow};
use xmedia_core::domain::user::UserId;

use crate::model::SourceRuntimeState;

/// Domain-agnostic persisted JS plugin record isolated per `user_id` across book, comic, music, and video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceRecord {
    pub id: Uuid,
    pub user_id: Uuid,
    pub domain: MediaKind,
    pub name: String,
    pub source_url: String,
    pub group_name: String,
    pub enabled: bool,
    pub weight: i64,
    pub raw_source: String,
    pub runtime_state: SourceRuntimeState,
    pub last_test_ok: Option<bool>,
    pub last_test_msg: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Atomic metadata patch applied to an existing `SourceRecord`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceMetadataUpdate {
    pub name: String,
    pub source_url: String,
    pub group_name: String,
    pub enabled: bool,
    pub weight: i64,
    pub raw_source: String,
    pub updated_at: Timestamp,
}

/// Persistence port for per-user plugins scoped to a media domain.
#[async_trait]
pub trait SourceRepository: Send + Sync {
    async fn list_all(&self) -> DomainResult<Vec<SourceRecord>>;

    async fn list_by_user(&self, user_id: Uuid) -> DomainResult<Vec<SourceRecord>> {
        Ok(self
            .list_all()
            .await?
            .into_iter()
            .filter(|r| r.user_id == user_id)
            .collect())
    }

    async fn find_by_id(&self, id: Uuid) -> DomainResult<Option<SourceRecord>>;

    async fn save(&self, record: &SourceRecord) -> DomainResult<()>;

    async fn update_metadata_if_exists(
        &self,
        id: Uuid,
        patch: SourceMetadataUpdate,
    ) -> DomainResult<Option<SourceRecord>>;

    async fn update_runtime_state(
        &self,
        id: Uuid,
        runtime_state: SourceRuntimeState,
        updated_at: Timestamp,
    ) -> DomainResult<()>;

    async fn update_test_result(
        &self,
        id: Uuid,
        ok: bool,
        message: String,
        updated_at: Timestamp,
    ) -> DomainResult<()>;

    async fn update_weight_if_exists(
        &self,
        id: Uuid,
        weight: i64,
        updated_at: Timestamp,
    ) -> DomainResult<Option<SourceRecord>>;

    async fn update_batch_fields_if_exists(
        &self,
        id: Uuid,
        enabled: Option<bool>,
        group_name: Option<String>,
        updated_at: Timestamp,
    ) -> DomainResult<bool>;

    async fn delete(&self, id: Uuid) -> DomainResult<()>;
}

/// Shared `SourceRepository` implementation backed by `xmedia_core`'s `user_plugins` table.
#[derive(Clone)]
pub struct CoreUserPluginSourceRepository {
    plugins: Arc<dyn UserPluginRepository>,
    domain: MediaKind,
}

impl CoreUserPluginSourceRepository {
    pub fn new(plugins: Arc<dyn UserPluginRepository>, domain: MediaKind) -> Self {
        Self { plugins, domain }
    }

    fn row_to_record(row: UserPluginRow) -> SourceRecord {
        let runtime_state = serde_json::from_value(row.runtime_state).unwrap_or_default();
        SourceRecord {
            id: row.id,
            user_id: row.user_id,
            domain: row.media_kind,
            name: super::helpers::clean_plugin_display_name(&row.name),
            source_url: row.source_url,
            group_name: row.group_name,
            enabled: row.enabled,
            weight: row.weight,
            raw_source: row.raw_source,
            runtime_state,
            last_test_ok: row.last_test_ok,
            last_test_msg: row.last_test_msg,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }

    fn record_to_row(&self, rec: &SourceRecord) -> UserPluginRow {
        UserPluginRow {
            id: rec.id,
            user_id: rec.user_id,
            media_kind: self.domain,
            name: rec.name.clone(),
            source_url: rec.source_url.clone(),
            group_name: rec.group_name.clone(),
            enabled: rec.enabled,
            weight: rec.weight,
            raw_source: rec.raw_source.clone(),
            runtime_state: serde_json::to_value(&rec.runtime_state)
                .unwrap_or_else(|_| serde_json::json!({})),
            last_test_ok: rec.last_test_ok,
            last_test_msg: rec.last_test_msg.clone(),
            created_at: rec.created_at,
            updated_at: rec.updated_at,
        }
    }

    async fn load_domain_record(&self, id: Uuid) -> DomainResult<Option<SourceRecord>> {
        Ok(self
            .plugins
            .find_by_id(id)
            .await?
            .filter(|r| r.media_kind == self.domain)
            .map(Self::row_to_record))
    }
}

#[async_trait]
impl SourceRepository for CoreUserPluginSourceRepository {
    async fn list_all(&self) -> DomainResult<Vec<SourceRecord>> {
        let rows = self.plugins.list_all(Some(self.domain)).await?;
        Ok(rows.into_iter().map(Self::row_to_record).collect())
    }

    async fn list_by_user(&self, user_id: Uuid) -> DomainResult<Vec<SourceRecord>> {
        let rows = self
            .plugins
            .list_by_user(UserId(user_id), Some(self.domain))
            .await?;
        Ok(rows.into_iter().map(Self::row_to_record).collect())
    }

    async fn find_by_id(&self, id: Uuid) -> DomainResult<Option<SourceRecord>> {
        self.load_domain_record(id).await
    }

    async fn save(&self, record: &SourceRecord) -> DomainResult<()> {
        let row = self.record_to_row(record);
        self.plugins.save(&row).await
    }

    async fn update_metadata_if_exists(
        &self,
        id: Uuid,
        patch: SourceMetadataUpdate,
    ) -> DomainResult<Option<SourceRecord>> {
        let Some(mut rec) = self.load_domain_record(id).await? else {
            return Ok(None);
        };
        rec.name = patch.name;
        rec.source_url = patch.source_url;
        rec.group_name = patch.group_name;
        rec.enabled = patch.enabled;
        rec.weight = patch.weight;
        rec.raw_source = patch.raw_source;
        rec.updated_at = patch.updated_at;
        self.save(&rec).await?;
        Ok(Some(rec))
    }

    async fn update_runtime_state(
        &self,
        id: Uuid,
        runtime_state: SourceRuntimeState,
        updated_at: Timestamp,
    ) -> DomainResult<()> {
        if let Some(mut rec) = self.load_domain_record(id).await? {
            rec.runtime_state = runtime_state;
            rec.updated_at = updated_at;
            self.save(&rec).await?;
        }
        Ok(())
    }

    async fn update_test_result(
        &self,
        id: Uuid,
        ok: bool,
        message: String,
        updated_at: Timestamp,
    ) -> DomainResult<()> {
        if let Some(mut rec) = self.load_domain_record(id).await? {
            rec.last_test_ok = Some(ok);
            rec.last_test_msg = Some(message);
            rec.updated_at = updated_at;
            self.save(&rec).await?;
        }
        Ok(())
    }

    async fn update_weight_if_exists(
        &self,
        id: Uuid,
        weight: i64,
        updated_at: Timestamp,
    ) -> DomainResult<Option<SourceRecord>> {
        let Some(mut rec) = self.load_domain_record(id).await? else {
            return Ok(None);
        };
        rec.weight = weight;
        rec.updated_at = updated_at;
        self.save(&rec).await?;
        Ok(Some(rec))
    }

    async fn update_batch_fields_if_exists(
        &self,
        id: Uuid,
        enabled: Option<bool>,
        group_name: Option<String>,
        updated_at: Timestamp,
    ) -> DomainResult<bool> {
        let Some(mut rec) = self.load_domain_record(id).await? else {
            return Ok(false);
        };
        if let Some(en) = enabled {
            rec.enabled = en;
        }
        if let Some(ref g) = group_name {
            rec.group_name = g.trim().to_string();
        }
        rec.updated_at = updated_at;
        self.save(&rec).await?;
        Ok(true)
    }

    async fn delete(&self, id: Uuid) -> DomainResult<()> {
        if self.load_domain_record(id).await?.is_some() {
            self.plugins.delete(id).await?;
        }
        Ok(())
    }
}
