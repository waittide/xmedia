mod interaction;
mod scrape_store;
mod user_data;

use std::collections::BTreeMap;

use async_trait::async_trait;
use jiff::Timestamp;

use crate::domain::error::{DomainError, DomainResult};
use crate::domain::library::{
    Library, LibraryId, LibraryKind, LibrarySettings, MediaKind, ScanStatus,
};
use crate::domain::repository::{
    LibraryMutation, LibraryRepository, UserLookup, UserMutation, UserRepository,
};
use crate::domain::user::{User, UserId, UserPreferences, UserRole};

use super::sql::{
    Db, SqlBuilder, SqlValue, row_fields, val_bool, val_json, val_opt_json, val_opt_timestamp,
    val_string, val_timestamp, val_uuid,
};

pub use interaction::SqlxInteractionRepository;
pub use scrape_store::SqlxScrapeStoreRepository;
pub use user_data::{
    SqlxOnlineLibraryItemRepository, SqlxSyncRecordRepository, SqlxUserActivityRepository,
    SqlxUserMediaBindingRepository, SqlxUserPluginRepository,
};

const USER_COLS: &str = "id, username, display_name, password_hash, subsonic_secret_enc, \
    api_key, role, is_active, preferences, created_at, updated_at";

const LIBRARY_COLS: &str = "id, name, localized_names, media_kind, is_managed, kind, \
    settings, scan_status, last_scanned_at, created_at, updated_at";

fn db_err(action: &str, err: impl std::fmt::Display) -> DomainError {
    DomainError::Persistence(format!("{action} failed: {err}"))
}

#[derive(Clone)]
pub struct SqlxUserRepository {
    db: Db,
}

impl SqlxUserRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    fn row_to_domain(row: &SqlValue) -> DomainResult<User> {
        let f = row_fields(row)?;
        if f.len() < 11 {
            return Err(DomainError::Persistence("short users row".into()));
        }
        let prefs: UserPreferences = val_json(&f[8])?;
        Ok(User {
            id: UserId(val_uuid(&f[0])?),
            username: val_string(&f[1])?,
            display_name: val_string(&f[2])?,
            password_hash: val_string(&f[3])?,
            subsonic_secret_enc: val_string(&f[4])?,
            api_key: val_string(&f[5])?,
            role: UserRole::parse(&val_string(&f[6])?)?,
            is_active: val_bool(&f[7])?,
            preferences: prefs.normalized(),
            created_at: val_timestamp(&f[9])?,
            updated_at: val_timestamp(&f[10])?,
        })
    }
}

#[async_trait]
impl UserRepository for SqlxUserRepository {
    async fn count(&self) -> DomainResult<u64> {
        let b = SqlBuilder::new(&self.db);
        let n = b
            .query_scalar_i64("SELECT COUNT(*) FROM users".into(), &self.db)
            .await
            .map_err(|e| db_err("count users", e))?;
        Ok(u64::try_from(n.max(0)).unwrap_or(0))
    }

    async fn find(&self, key: UserLookup<'_>) -> DomainResult<Option<User>> {
        let mut b = SqlBuilder::new(&self.db);
        let (cond, action) = match key {
            UserLookup::Id(id) => (format!("id = {}", b.bind_uuid(id.0)), "find user by id"),
            UserLookup::Username(username) => (
                format!("username = {}", b.bind_str(username)),
                "find user by username",
            ),
            UserLookup::ApiKey(api_key) => (
                format!("api_key = {}", b.bind_str(api_key)),
                "find user by api_key",
            ),
        };
        let sql = format!("SELECT {USER_COLS} FROM users WHERE {cond} LIMIT 1");
        let opt = b
            .exec_optional_row(sql, &self.db)
            .await
            .map_err(|e| db_err(action, e))?;
        opt.as_ref().map(Self::row_to_domain).transpose()
    }

    async fn list_all(&self) -> DomainResult<Vec<User>> {
        let b = SqlBuilder::new(&self.db);
        let rows = b
            .exec_rows(format!("SELECT {USER_COLS} FROM users"), &self.db)
            .await
            .map_err(|e| db_err("list users", e))?;
        let mut users: Vec<User> = rows
            .iter()
            .map(Self::row_to_domain)
            .collect::<DomainResult<_>>()?;
        users.sort_by_key(|a| a.created_at);
        Ok(users)
    }

    async fn save(&self, user: &User) -> DomainResult<()> {
        let mut probe = SqlBuilder::new(&self.db);
        let pid = probe.bind_uuid(user.id.0);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM users WHERE id = {pid} LIMIT 1"),
                &self.db,
            )
            .await
            .map_err(|e| db_err("probe user", e))?
            .is_some();

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_username = b.bind_str(&user.username);
            let p_display = b.bind_str(&user.display_name);
            let p_pw = b.bind_str(&user.password_hash);
            let p_sub = b.bind_str(&user.subsonic_secret_enc);
            let p_key = b.bind_str(&user.api_key);
            let p_role = b.bind_str(user.role.as_str());
            let p_active = b.bind_bool(user.is_active);
            let p_prefs = b.bind_json(&user.preferences)?;
            let p_updated = b.bind_timestamp(user.updated_at);
            let p_id = b.bind_uuid(user.id.0);
            let sql = format!(
                "UPDATE users SET username = {p_username}, display_name = {p_display}, \
                 password_hash = {p_pw}, subsonic_secret_enc = {p_sub}, api_key = {p_key}, \
                 role = {p_role}, is_active = {p_active}, preferences = {p_prefs}, \
                 updated_at = {p_updated} WHERE id = {p_id}"
            );
            b.exec_stmt(sql, &self.db)
                .await
                .map_err(|e| db_err("update user", e))?;
        } else {
            let p_id = b.bind_uuid(user.id.0);
            let p_username = b.bind_str(&user.username);
            let p_display = b.bind_str(&user.display_name);
            let p_pw = b.bind_str(&user.password_hash);
            let p_sub = b.bind_str(&user.subsonic_secret_enc);
            let p_key = b.bind_str(&user.api_key);
            let p_role = b.bind_str(user.role.as_str());
            let p_active = b.bind_bool(user.is_active);
            let p_prefs = b.bind_json(&user.preferences)?;
            let p_created = b.bind_timestamp(user.created_at);
            let p_updated = b.bind_timestamp(user.updated_at);
            let sql = format!(
                "INSERT INTO users ({USER_COLS}) VALUES \
                 ({p_id}, {p_username}, {p_display}, {p_pw}, {p_sub}, {p_key}, \
                  {p_role}, {p_active}, {p_prefs}, {p_created}, {p_updated})"
            );
            b.exec_stmt(sql, &self.db)
                .await
                .map_err(|e| db_err("insert user", e))?;
        }
        Ok(())
    }

    async fn update(
        &self,
        id: UserId,
        patch: UserMutation<'_>,
        updated_at: Timestamp,
    ) -> DomainResult<bool> {
        let mut probe = SqlBuilder::new(&self.db);
        let pid = probe.bind_uuid(id.0);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM users WHERE id = {pid} LIMIT 1"),
                &self.db,
            )
            .await
            .map_err(|e| db_err("probe user", e))?
            .is_some();
        if !exists {
            return Ok(false);
        }

        let mut b = SqlBuilder::new(&self.db);
        match patch {
            UserMutation::Preferences(preferences) => {
                let p_prefs = b.bind_json(preferences)?;
                let p_ts = b.bind_timestamp(updated_at);
                let p_id = b.bind_uuid(id.0);
                let sql = format!(
                    "UPDATE users SET preferences = {p_prefs}, updated_at = {p_ts} WHERE id = {p_id}"
                );
                b.exec_stmt(sql, &self.db)
                    .await
                    .map_err(|e| db_err("update user preferences", e))?;
            }
            UserMutation::Credentials {
                password_hash,
                subsonic_secret_enc,
            } => {
                let p_pw = b.bind_str(password_hash);
                let p_sub = b.bind_str(subsonic_secret_enc);
                let p_ts = b.bind_timestamp(updated_at);
                let p_id = b.bind_uuid(id.0);
                let sql = format!(
                    "UPDATE users SET password_hash = {p_pw}, subsonic_secret_enc = {p_sub}, \
                     updated_at = {p_ts} WHERE id = {p_id}"
                );
                b.exec_stmt(sql, &self.db)
                    .await
                    .map_err(|e| db_err("update user credentials", e))?;
            }
            UserMutation::ApiKey(api_key) => {
                let p_key = b.bind_str(api_key);
                let p_ts = b.bind_timestamp(updated_at);
                let p_id = b.bind_uuid(id.0);
                let sql = format!(
                    "UPDATE users SET api_key = {p_key}, updated_at = {p_ts} WHERE id = {p_id}"
                );
                b.exec_stmt(sql, &self.db)
                    .await
                    .map_err(|e| db_err("update user api_key", e))?;
            }
        }
        Ok(true)
    }

    async fn delete(&self, id: UserId) -> DomainResult<()> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id.0);
        b.exec_stmt(format!("DELETE FROM users WHERE id = {p_id}"), &self.db)
            .await
            .map_err(|e| db_err("delete user", e))?;
        Ok(())
    }
}

#[derive(Clone)]
pub struct SqlxLibraryRepository {
    db: Db,
}

impl SqlxLibraryRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    fn row_to_domain(row: &SqlValue) -> DomainResult<Library> {
        let f = row_fields(row)?;
        if f.len() < 11 {
            return Err(DomainError::Persistence("short libraries row".into()));
        }
        let localized_names: BTreeMap<String, String> = val_opt_json(&f[2])?.unwrap_or_default();
        let kind: LibraryKind = val_json(&f[5])?;
        let settings: LibrarySettings = val_opt_json::<LibrarySettings>(&f[6])?
            .map(LibrarySettings::normalized)
            .unwrap_or_default();
        let scan_status: ScanStatus = val_json(&f[7])?;
        Ok(Library {
            id: LibraryId(val_uuid(&f[0])?),
            name: val_string(&f[1])?,
            localized_names,
            media_kind: MediaKind::parse(&val_string(&f[3])?)?,
            kind,
            settings,
            scan_status,
            last_scanned_at: val_opt_timestamp(&f[8])?,
            created_at: val_timestamp(&f[9])?,
            updated_at: val_timestamp(&f[10])?,
        })
    }

    fn map_sorted(rows: Vec<SqlValue>) -> DomainResult<Vec<Library>> {
        let mut libs: Vec<Library> = rows
            .iter()
            .map(Self::row_to_domain)
            .collect::<DomainResult<_>>()?;
        libs.sort_by_key(|a| a.created_at);
        Ok(libs)
    }
}

#[async_trait]
impl LibraryRepository for SqlxLibraryRepository {
    async fn find_by_id(&self, id: LibraryId) -> DomainResult<Option<Library>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id.0);
        let opt = b
            .exec_optional_row(
                format!("SELECT {LIBRARY_COLS} FROM libraries WHERE id = {p_id} LIMIT 1"),
                &self.db,
            )
            .await
            .map_err(|e| db_err("find library", e))?;
        opt.as_ref().map(Self::row_to_domain).transpose()
    }

    async fn find_managed_by_media(&self, media_kind: MediaKind) -> DomainResult<Option<Library>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_kind = b.bind_str(media_kind.as_str());
        let p_managed = b.bind_bool(true);
        let opt = b
            .exec_optional_row(
                format!(
                    "SELECT {LIBRARY_COLS} FROM libraries WHERE media_kind = {p_kind} AND is_managed = {p_managed} LIMIT 1"
                ),
                &self.db,
            )
            .await
            .map_err(|e| db_err("query managed library", e))?;
        opt.as_ref().map(Self::row_to_domain).transpose()
    }

    async fn list(&self, media_kind: Option<MediaKind>) -> DomainResult<Vec<Library>> {
        let mut b = SqlBuilder::new(&self.db);
        let rows = match media_kind {
            Some(kind) => {
                let p_kind = b.bind_str(kind.as_str());
                b.exec_rows(
                    format!("SELECT {LIBRARY_COLS} FROM libraries WHERE media_kind = {p_kind}"),
                    &self.db,
                )
                .await
                .map_err(|e| db_err("list media libraries", e))?
            }
            None => b
                .exec_rows(format!("SELECT {LIBRARY_COLS} FROM libraries"), &self.db)
                .await
                .map_err(|e| db_err("list libraries", e))?,
        };
        Self::map_sorted(rows)
    }

    async fn save(&self, library: &Library) -> DomainResult<()> {
        let mut probe = SqlBuilder::new(&self.db);
        let pid = probe.bind_uuid(library.id.0);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM libraries WHERE id = {pid} LIMIT 1"),
                &self.db,
            )
            .await
            .map_err(|e| db_err("probe library", e))?
            .is_some();

        let localized_opt =
            (!library.localized_names.is_empty()).then_some(&library.localized_names);
        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_name = b.bind_str(&library.name);
            let p_loc = b.bind_opt_json(localized_opt)?;
            let p_media = b.bind_str(library.media_kind.as_str());
            let p_managed = b.bind_bool(library.kind.is_managed());
            let p_kind = b.bind_json(&library.kind)?;
            let p_settings = b.bind_json(&library.settings)?;
            let p_scan = b.bind_json(&library.scan_status)?;
            let p_last = b.bind_opt_timestamp(library.last_scanned_at);
            let p_updated = b.bind_timestamp(library.updated_at);
            let p_id = b.bind_uuid(library.id.0);
            let sql = format!(
                "UPDATE libraries SET name = {p_name}, localized_names = {p_loc}, \
                 media_kind = {p_media}, is_managed = {p_managed}, kind = {p_kind}, \
                 settings = {p_settings}, scan_status = {p_scan}, last_scanned_at = {p_last}, \
                 updated_at = {p_updated} WHERE id = {p_id}"
            );
            b.exec_stmt(sql, &self.db)
                .await
                .map_err(|e| db_err("update library", e))?;
        } else {
            let p_id = b.bind_uuid(library.id.0);
            let p_name = b.bind_str(&library.name);
            let p_loc = b.bind_opt_json(localized_opt)?;
            let p_media = b.bind_str(library.media_kind.as_str());
            let p_managed = b.bind_bool(library.kind.is_managed());
            let p_kind = b.bind_json(&library.kind)?;
            let p_settings = b.bind_json(&library.settings)?;
            let p_scan = b.bind_json(&library.scan_status)?;
            let p_last = b.bind_opt_timestamp(library.last_scanned_at);
            let p_created = b.bind_timestamp(library.created_at);
            let p_updated = b.bind_timestamp(library.updated_at);
            let sql = format!(
                "INSERT INTO libraries ({LIBRARY_COLS}) VALUES \
                 ({p_id}, {p_name}, {p_loc}, {p_media}, {p_managed}, {p_kind}, \
                  {p_settings}, {p_scan}, {p_last}, {p_created}, {p_updated})"
            );
            b.exec_stmt(sql, &self.db)
                .await
                .map_err(|e| db_err("insert library", e))?;
        }
        Ok(())
    }

    async fn update(
        &self,
        id: LibraryId,
        patch: LibraryMutation<'_>,
        updated_at: Timestamp,
    ) -> DomainResult<bool> {
        let mut probe = SqlBuilder::new(&self.db);
        let pid = probe.bind_uuid(id.0);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM libraries WHERE id = {pid} LIMIT 1"),
                &self.db,
            )
            .await
            .map_err(|e| db_err("probe library", e))?
            .is_some();
        if !exists {
            return Ok(false);
        }

        let mut b = SqlBuilder::new(&self.db);
        match patch {
            LibraryMutation::Name(name) => {
                let p_name = b.bind_str(name);
                let p_ts = b.bind_timestamp(updated_at);
                let p_id = b.bind_uuid(id.0);
                b.exec_stmt(
                    format!("UPDATE libraries SET name = {p_name}, updated_at = {p_ts} WHERE id = {p_id}"),
                    &self.db,
                )
                .await
                .map_err(|e| db_err("update library name", e))?;
            }
            LibraryMutation::LocalizedNames(localized_names) => {
                let localized_opt = (!localized_names.is_empty()).then_some(localized_names);
                let p_loc = b.bind_opt_json(localized_opt)?;
                let p_ts = b.bind_timestamp(updated_at);
                let p_id = b.bind_uuid(id.0);
                b.exec_stmt(
                    format!("UPDATE libraries SET localized_names = {p_loc}, updated_at = {p_ts} WHERE id = {p_id}"),
                    &self.db,
                )
                .await
                .map_err(|e| db_err("update library localized names", e))?;
            }
            LibraryMutation::Settings(settings) => {
                let p_settings = b.bind_json(settings)?;
                let p_ts = b.bind_timestamp(updated_at);
                let p_id = b.bind_uuid(id.0);
                b.exec_stmt(
                    format!("UPDATE libraries SET settings = {p_settings}, updated_at = {p_ts} WHERE id = {p_id}"),
                    &self.db,
                )
                .await
                .map_err(|e| db_err("update library settings", e))?;
            }
            LibraryMutation::ScanState {
                status,
                last_scanned_at,
            } => {
                let p_status = b.bind_json(status)?;
                let p_last = b.bind_opt_timestamp(last_scanned_at);
                let p_ts = b.bind_timestamp(updated_at);
                let p_id = b.bind_uuid(id.0);
                b.exec_stmt(
                    format!(
                        "UPDATE libraries SET scan_status = {p_status}, last_scanned_at = {p_last}, \
                         updated_at = {p_ts} WHERE id = {p_id}"
                    ),
                    &self.db,
                )
                .await
                .map_err(|e| db_err("update library scan state", e))?;
            }
        }
        Ok(true)
    }

    async fn delete(&self, id: LibraryId) -> DomainResult<()> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id.0);
        b.exec_stmt(format!("DELETE FROM libraries WHERE id = {p_id}"), &self.db)
            .await
            .map_err(|e| db_err("delete library", e))?;
        Ok(())
    }
}
