pub mod concurrency;
pub mod crud;
pub mod crypto;
pub mod html;
pub mod http;
pub mod js_runtime;
pub mod model;
pub mod plugin_v2;
pub mod proxy;
pub mod rate_limit;

#[doc(hidden)]
pub mod __macro_reexports {
    pub use async_trait::async_trait;
    pub use jiff::Timestamp;
    pub use uuid::Uuid;
    pub use xmedia_core::domain::error::DomainResult;
}

/// Implements `SourceRepository` for a thin domain wrapper struct whose `inner` field implements
/// `SourceRepository` (typically `CoreUserPluginSourceRepository`).
#[macro_export]
macro_rules! delegate_source_repository {
    ($ty:ty) => {
        #[$crate::__macro_reexports::async_trait]
        impl $crate::crud::SourceRepository for $ty {
            async fn list_all(
                &self,
            ) -> $crate::__macro_reexports::DomainResult<Vec<$crate::crud::SourceRecord>> {
                self.inner.list_all().await
            }

            async fn list_by_user(
                &self,
                user_id: $crate::__macro_reexports::Uuid,
            ) -> $crate::__macro_reexports::DomainResult<Vec<$crate::crud::SourceRecord>> {
                self.inner.list_by_user(user_id).await
            }

            async fn find_by_id(
                &self,
                id: $crate::__macro_reexports::Uuid,
            ) -> $crate::__macro_reexports::DomainResult<Option<$crate::crud::SourceRecord>> {
                self.inner.find_by_id(id).await
            }

            async fn save(
                &self,
                record: &$crate::crud::SourceRecord,
            ) -> $crate::__macro_reexports::DomainResult<()> {
                self.inner.save(record).await
            }

            async fn update_metadata_if_exists(
                &self,
                id: $crate::__macro_reexports::Uuid,
                patch: $crate::crud::SourceMetadataUpdate,
            ) -> $crate::__macro_reexports::DomainResult<Option<$crate::crud::SourceRecord>> {
                self.inner.update_metadata_if_exists(id, patch).await
            }

            async fn update_runtime_state(
                &self,
                id: $crate::__macro_reexports::Uuid,
                runtime_state: $crate::model::SourceRuntimeState,
                updated_at: $crate::__macro_reexports::Timestamp,
            ) -> $crate::__macro_reexports::DomainResult<()> {
                self.inner
                    .update_runtime_state(id, runtime_state, updated_at)
                    .await
            }

            async fn update_test_result(
                &self,
                id: $crate::__macro_reexports::Uuid,
                ok: bool,
                message: String,
                updated_at: $crate::__macro_reexports::Timestamp,
            ) -> $crate::__macro_reexports::DomainResult<()> {
                self.inner
                    .update_test_result(id, ok, message, updated_at)
                    .await
            }

            async fn update_weight_if_exists(
                &self,
                id: $crate::__macro_reexports::Uuid,
                weight: i64,
                updated_at: $crate::__macro_reexports::Timestamp,
            ) -> $crate::__macro_reexports::DomainResult<Option<$crate::crud::SourceRecord>> {
                self.inner
                    .update_weight_if_exists(id, weight, updated_at)
                    .await
            }

            async fn update_batch_fields_if_exists(
                &self,
                id: $crate::__macro_reexports::Uuid,
                enabled: Option<bool>,
                group_name: Option<String>,
                updated_at: $crate::__macro_reexports::Timestamp,
            ) -> $crate::__macro_reexports::DomainResult<bool> {
                self.inner
                    .update_batch_fields_if_exists(id, enabled, group_name, updated_at)
                    .await
            }

            async fn delete(
                &self,
                id: $crate::__macro_reexports::Uuid,
            ) -> $crate::__macro_reexports::DomainResult<()> {
                self.inner.delete(id).await
            }
        }
    };
}

#[cfg(test)]
mod guard_tests;
