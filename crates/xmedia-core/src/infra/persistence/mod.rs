pub mod repositories;
pub mod sql;

use std::path::Path;

use tracing::info;

use crate::domain::error::{DomainError, DomainResult};

pub use sql::{Db, DbPool, SqlDialect};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CoreSchemaMigrationReport {
    pub bindings_table_created: bool,
    pub plugins_table_created: bool,
}

/// Logical SQL column type mapped cleanly across SQLite, PostgreSQL, and MySQL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlColType {
    /// 16-byte UUID (`BLOB` / `UUID` / `BINARY(16)`).
    Uuid,
    /// Short indexable / primary-key / unique string (`TEXT` / `TEXT` / `VARCHAR(255)`).
    VarChar,
    /// Arbitrary-length text / JSON / source code (`TEXT` / `TEXT` / `LONGTEXT`).
    Text,
    /// 64-bit integer (`INTEGER` / `BIGINT` / `BIGINT`).
    BigInt,
    /// 64-bit IEEE float (`REAL` / `DOUBLE PRECISION` / `DOUBLE`).
    Double,
    /// Boolean (`INTEGER` / `BOOLEAN` / `TINYINT(1)`).
    Bool,
    /// RFC3339 UTC timestamp string (`TEXT` / `TEXT` / `VARCHAR(64)`).
    Timestamp,
}

impl SqlColType {
    pub const fn sql_type(self, dialect: SqlDialect) -> &'static str {
        match (self, dialect) {
            (Self::Uuid, SqlDialect::Sqlite) => "BLOB",
            (Self::Uuid, SqlDialect::Postgresql) => "UUID",
            (Self::Uuid, SqlDialect::Mysql) => "BINARY(16)",
            (Self::VarChar, SqlDialect::Sqlite | SqlDialect::Postgresql) => "TEXT",
            (Self::VarChar, SqlDialect::Mysql) => "VARCHAR(255)",
            (Self::Text, SqlDialect::Sqlite | SqlDialect::Postgresql) => "TEXT",
            (Self::Text, SqlDialect::Mysql) => "LONGTEXT",
            (Self::BigInt, SqlDialect::Sqlite) => "INTEGER",
            (Self::BigInt, SqlDialect::Postgresql | SqlDialect::Mysql) => "BIGINT",
            (Self::Double, SqlDialect::Sqlite) => "REAL",
            (Self::Double, SqlDialect::Postgresql) => "DOUBLE PRECISION",
            (Self::Double, SqlDialect::Mysql) => "DOUBLE",
            (Self::Bool, SqlDialect::Sqlite) => "INTEGER",
            (Self::Bool, SqlDialect::Postgresql) => "BOOLEAN",
            (Self::Bool, SqlDialect::Mysql) => "TINYINT(1)",
            (Self::Timestamp, SqlDialect::Sqlite | SqlDialect::Postgresql) => "TEXT",
            (Self::Timestamp, SqlDialect::Mysql) => "VARCHAR(64)",
        }
    }
}

/// Column definition for dialect-aware `CREATE TABLE IF NOT EXISTS`.
#[derive(Debug, Clone, Copy)]
pub struct SqlTableCol {
    pub name: &'static str,
    pub col_type: SqlColType,
    pub nullable: bool,
    pub primary_key: bool,
    pub unique: bool,
}

impl SqlTableCol {
    pub const fn pk(name: &'static str, col_type: SqlColType) -> Self {
        Self {
            name,
            col_type,
            nullable: false,
            primary_key: true,
            unique: false,
        }
    }

    pub const fn not_null(name: &'static str, col_type: SqlColType) -> Self {
        Self {
            name,
            col_type,
            nullable: false,
            primary_key: false,
            unique: false,
        }
    }

    pub const fn nullable(name: &'static str, col_type: SqlColType) -> Self {
        Self {
            name,
            col_type,
            nullable: true,
            primary_key: false,
            unique: false,
        }
    }

    pub const fn unique(name: &'static str, col_type: SqlColType) -> Self {
        Self {
            name,
            col_type,
            nullable: false,
            primary_key: false,
            unique: true,
        }
    }

    fn render(self, dialect: SqlDialect) -> String {
        let mut out = format!("{} {}", self.name, self.col_type.sql_type(dialect));
        if !self.nullable {
            out.push_str(" NOT NULL");
        }
        if self.primary_key {
            out.push_str(" PRIMARY KEY");
        } else if self.unique {
            out.push_str(" UNIQUE");
        }
        out
    }
}

/// Creates a table idempotently using dialect-appropriate column types, then ensures all
/// secondary indexes exist.
pub async fn ensure_sql_table(
    db: &Db,
    table: &str,
    columns: &[SqlTableCol],
    indexes: &[(&str, &str)],
) -> DomainResult<()> {
    let dialect = db.dialect();
    let col_defs: Vec<String> = columns.iter().map(|c| c.render(dialect)).collect();
    let ddl = format!(
        "CREATE TABLE IF NOT EXISTS {table} ({})",
        col_defs.join(", ")
    );
    db.exec_raw_stmt(&ddl)
        .await
        .map_err(|e| DomainError::Persistence(format!("failed to ensure table {table}: {e}")))?;
    for (idx_name, cols_expr) in indexes {
        let spec = format!("{table} ({cols_expr})");
        ensure_sql_index(db, idx_name, &spec).await?;
    }
    Ok(())
}

pub async fn is_core_schema_initialized(db: &Db) -> bool {
    sql_table_exists(db, "users").await && sql_table_exists(db, "libraries").await
}

fn is_mysql_duplicate_index(msg: &str) -> bool {
    msg.contains("1061") || msg.to_ascii_lowercase().contains("duplicate key name")
}

fn is_duplicate_column_error(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("duplicate column") || lower.contains("already exists") || msg.contains("1060")
}

/// Dialect-aware column specification for idempotent legacy schema migrations.
#[derive(Debug, Clone, Copy)]
pub struct SqlColumnSpec {
    pub name: &'static str,
    pub sqlite_def: &'static str,
    pub postgres_def: &'static str,
    pub mysql_def: &'static str,
}

impl SqlColumnSpec {
    pub const fn new(
        name: &'static str,
        sqlite_def: &'static str,
        postgres_def: &'static str,
        mysql_def: &'static str,
    ) -> Self {
        Self {
            name,
            sqlite_def,
            postgres_def,
            mysql_def,
        }
    }

    pub const fn text_nullable(name: &'static str) -> Self {
        Self::new(name, "TEXT", "TEXT", "TEXT")
    }

    pub const fn varchar_nullable(name: &'static str) -> Self {
        Self::new(name, "TEXT", "TEXT", "VARCHAR(255)")
    }

    pub const fn real_nullable(name: &'static str) -> Self {
        Self::new(name, "REAL", "DOUBLE PRECISION", "DOUBLE")
    }

    pub const fn uuid_nullable(name: &'static str) -> Self {
        Self::new(name, "BLOB", "UUID", "BINARY(16)")
    }

    fn definition_for(&self, dialect: SqlDialect) -> &'static str {
        match dialect {
            SqlDialect::Postgresql => self.postgres_def,
            SqlDialect::Mysql => self.mysql_def,
            SqlDialect::Sqlite => self.sqlite_def,
        }
    }
}

/// Checks whether a SQL table exists without failing on missing newer columns.
pub async fn sql_table_exists(db: &Db, table: &str) -> bool {
    db.exec_raw_query(&format!("SELECT 1 FROM {table} LIMIT 1"))
        .await
        .is_ok()
}

/// Ensures every column in `columns` exists on an existing table, issuing
/// dialect-aware `ALTER TABLE ADD COLUMN` statements for any missing ones.
pub async fn ensure_sql_columns(
    db: &Db,
    table: &str,
    columns: &[SqlColumnSpec],
) -> DomainResult<usize> {
    let mut added = 0usize;
    for col in columns {
        let probe = format!("SELECT {} FROM {table} LIMIT 1", col.name);
        if db.exec_raw_query(&probe).await.is_ok() {
            continue;
        }
        let col_def = col.definition_for(db.dialect());
        let ddl = format!("ALTER TABLE {table} ADD COLUMN {} {col_def}", col.name);
        match db.exec_raw_stmt(&ddl).await {
            Ok(_) => {
                info!("migrated legacy table {table}: added column {}", col.name);
                added += 1;
            }
            Err(err) => {
                if !is_duplicate_column_error(&err.to_string()) {
                    return Err(DomainError::Persistence(format!(
                        "failed to add column {table}.{}: {err}",
                        col.name
                    )));
                }
            }
        }
    }
    Ok(added)
}

/// Ensures a secondary SQL index exists across SQLite, PostgreSQL, MariaDB, and MySQL.
pub async fn ensure_sql_index(db: &Db, index_name: &str, table_and_cols: &str) -> DomainResult<()> {
    if matches!(db.dialect(), SqlDialect::Mysql) {
        let ddl = format!("CREATE INDEX {index_name} ON {table_and_cols}");
        if let Err(err) = db.exec_raw_stmt(&ddl).await {
            let msg = err.to_string();
            if !is_mysql_duplicate_index(&msg) {
                return Err(DomainError::Persistence(format!(
                    "failed to ensure index {index_name}: {err}"
                )));
            }
        }
        return Ok(());
    }
    let ddl = format!("CREATE INDEX IF NOT EXISTS {index_name} ON {table_and_cols}");
    db.exec_raw_stmt(&ddl).await.map_err(|e| {
        DomainError::Persistence(format!("failed to ensure index {index_name}: {e}"))
    })?;
    Ok(())
}

/// Ensures all core tables, indexes, and legacy columns exist idempotently.
pub async fn ensure_core_schema(db: &Db) -> DomainResult<CoreSchemaMigrationReport> {
    let was_initialized = is_core_schema_initialized(db).await;
    let bindings_existed = was_initialized && sql_table_exists(db, "user_media_bindings").await;
    let plugins_existed = was_initialized && sql_table_exists(db, "user_plugins").await;

    ensure_sql_table(
        db,
        "users",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::unique("username", SqlColType::VarChar),
            SqlTableCol::not_null("display_name", SqlColType::Text),
            SqlTableCol::not_null("password_hash", SqlColType::Text),
            SqlTableCol::not_null("subsonic_secret_enc", SqlColType::Text),
            SqlTableCol::unique("api_key", SqlColType::VarChar),
            SqlTableCol::not_null("role", SqlColType::VarChar),
            SqlTableCol::not_null("is_active", SqlColType::Bool),
            SqlTableCol::not_null("preferences", SqlColType::Text),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[],
    )
    .await?;

    ensure_sql_table(
        db,
        "libraries",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("name", SqlColType::Text),
            SqlTableCol::nullable("localized_names", SqlColType::Text),
            SqlTableCol::not_null("media_kind", SqlColType::VarChar),
            SqlTableCol::not_null("is_managed", SqlColType::Bool),
            SqlTableCol::not_null("kind", SqlColType::Text),
            SqlTableCol::nullable("settings", SqlColType::Text),
            SqlTableCol::not_null("scan_status", SqlColType::Text),
            SqlTableCol::nullable("last_scanned_at", SqlColType::Timestamp),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_libraries_media_kind", "media_kind"),
            ("idx_libraries_is_managed", "is_managed"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "online_library_items",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("media_kind", SqlColType::VarChar),
            SqlTableCol::not_null("source_kind", SqlColType::VarChar),
            SqlTableCol::not_null("source_id", SqlColType::VarChar),
            SqlTableCol::not_null("item_key", SqlColType::Text),
            SqlTableCol::not_null("title", SqlColType::Text),
            SqlTableCol::nullable("subtitle", SqlColType::Text),
            SqlTableCol::nullable("cover_url", SqlColType::Text),
            SqlTableCol::nullable("intro", SqlColType::Text),
            SqlTableCol::nullable("kind", SqlColType::VarChar),
            SqlTableCol::not_null("extra", SqlColType::Text),
            SqlTableCol::not_null("favorite", SqlColType::Bool),
            SqlTableCol::nullable("favorited_at", SqlColType::Timestamp),
            SqlTableCol::not_null("progress", SqlColType::Text),
            SqlTableCol::nullable("progress_at", SqlColType::Timestamp),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_online_library_items_user_id", "user_id"),
            ("idx_online_library_items_media_kind", "media_kind"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "user_activity_daily",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("media_kind", SqlColType::VarChar),
            SqlTableCol::not_null("activity_date", SqlColType::VarChar),
            SqlTableCol::not_null("duration_secs", SqlColType::BigInt),
            SqlTableCol::not_null("active_sessions", SqlColType::BigInt),
            SqlTableCol::nullable("last_item_title", SqlColType::Text),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_user_activity_daily_user_id", "user_id"),
            ("idx_user_activity_daily_media_kind", "media_kind"),
            ("idx_user_activity_daily_activity_date", "activity_date"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "user_media_bindings",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("media_kind", SqlColType::VarChar),
            SqlTableCol::not_null("item_id", SqlColType::Uuid),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_user_media_bindings_user_id", "user_id"),
            ("idx_user_media_bindings_media_kind", "media_kind"),
            ("idx_user_media_bindings_item_id", "item_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "user_plugins",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("media_kind", SqlColType::VarChar),
            SqlTableCol::not_null("name", SqlColType::Text),
            SqlTableCol::not_null("source_url", SqlColType::Text),
            SqlTableCol::not_null("group_name", SqlColType::Text),
            SqlTableCol::not_null("enabled", SqlColType::Bool),
            SqlTableCol::not_null("weight", SqlColType::BigInt),
            SqlTableCol::not_null("raw_source", SqlColType::Text),
            SqlTableCol::not_null("runtime_state", SqlColType::Text),
            SqlTableCol::nullable("last_test_ok", SqlColType::Bool),
            SqlTableCol::nullable("last_test_msg", SqlColType::Text),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_user_plugins_user_id", "user_id"),
            ("idx_user_plugins_media_kind", "media_kind"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "sync_records",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("scope", SqlColType::VarChar),
            SqlTableCol::not_null("entity_key", SqlColType::VarChar),
            SqlTableCol::not_null("seq", SqlColType::BigInt),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
            SqlTableCol::not_null("deleted", SqlColType::Bool),
            SqlTableCol::not_null("device_id", SqlColType::VarChar),
            SqlTableCol::not_null("payload", SqlColType::Text),
            SqlTableCol::not_null("applied_locally", SqlColType::Bool),
        ],
        &[
            ("idx_sync_records_user_id", "user_id"),
            ("idx_sync_records_scope", "scope"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "media_comments",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("media_kind", SqlColType::VarChar),
            SqlTableCol::not_null("target_scope", SqlColType::VarChar),
            SqlTableCol::not_null("item_hash", SqlColType::VarChar),
            SqlTableCol::not_null("target_hash", SqlColType::VarChar),
            SqlTableCol::not_null("target_key", SqlColType::Text),
            SqlTableCol::not_null("sub_key", SqlColType::Text),
            SqlTableCol::not_null("anchor_type", SqlColType::VarChar),
            SqlTableCol::not_null("anchor_value", SqlColType::VarChar),
            SqlTableCol::nullable("parent_id", SqlColType::Uuid),
            SqlTableCol::nullable("reply_to_user_name", SqlColType::Text),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("author_name", SqlColType::Text),
            SqlTableCol::not_null("content", SqlColType::Text),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_media_comments_media_kind", "media_kind"),
            ("idx_media_comments_item_hash", "item_hash"),
            ("idx_media_comments_target_hash", "target_hash"),
            ("idx_media_comments_parent_id", "parent_id"),
            ("idx_media_comments_user_id", "user_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "media_danmaku",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("media_kind", SqlColType::VarChar),
            SqlTableCol::not_null("target_scope", SqlColType::VarChar),
            SqlTableCol::not_null("item_hash", SqlColType::VarChar),
            SqlTableCol::not_null("target_hash", SqlColType::VarChar),
            SqlTableCol::not_null("target_key", SqlColType::Text),
            SqlTableCol::not_null("sub_key", SqlColType::Text),
            SqlTableCol::not_null("anchor_ms", SqlColType::BigInt),
            SqlTableCol::nullable("page_index", SqlColType::BigInt),
            SqlTableCol::nullable("paragraph_index", SqlColType::BigInt),
            SqlTableCol::not_null("mode", SqlColType::VarChar),
            SqlTableCol::not_null("color", SqlColType::VarChar),
            SqlTableCol::not_null("text", SqlColType::Text),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("author_name", SqlColType::Text),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_media_danmaku_media_kind", "media_kind"),
            ("idx_media_danmaku_item_hash", "item_hash"),
            ("idx_media_danmaku_target_hash", "target_hash"),
            ("idx_media_danmaku_user_id", "user_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "scrape_review_items",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("media_kind", SqlColType::VarChar),
            SqlTableCol::not_null("entity_key", SqlColType::VarChar),
            SqlTableCol::not_null("entity_kind", SqlColType::VarChar),
            SqlTableCol::not_null("entity_id", SqlColType::Uuid),
            SqlTableCol::not_null("library_id", SqlColType::Uuid),
            SqlTableCol::not_null("library_name", SqlColType::Text),
            SqlTableCol::not_null("current_title", SqlColType::Text),
            SqlTableCol::nullable("current_subtitle", SqlColType::Text),
            SqlTableCol::not_null("payload_json", SqlColType::Text),
            SqlTableCol::not_null("confidence_score", SqlColType::BigInt),
            SqlTableCol::not_null("confidence_tier", SqlColType::VarChar),
            SqlTableCol::not_null("write_sidecar_default", SqlColType::Bool),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_scrape_review_items_media_kind", "media_kind"),
            ("idx_scrape_review_items_entity_key", "entity_key"),
            ("idx_scrape_review_items_library_id", "library_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "media_scrape_states",
        &[
            SqlTableCol::pk("entity_key", SqlColType::VarChar),
            SqlTableCol::not_null("media_kind", SqlColType::VarChar),
            SqlTableCol::not_null("entity_kind", SqlColType::VarChar),
            SqlTableCol::not_null("entity_id", SqlColType::Uuid),
            SqlTableCol::not_null("library_id", SqlColType::Uuid),
            SqlTableCol::not_null("external_ids", SqlColType::Text),
            SqlTableCol::not_null("locked_fields", SqlColType::Text),
            SqlTableCol::nullable("last_scraped_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_media_scrape_states_media_kind", "media_kind"),
            ("idx_media_scrape_states_entity_id", "entity_id"),
            ("idx_media_scrape_states_library_id", "library_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "scraper_plugins",
        &[
            SqlTableCol::pk("id", SqlColType::VarChar),
            SqlTableCol::not_null("script", SqlColType::Text),
            SqlTableCol::not_null("version", SqlColType::VarChar),
            SqlTableCol::nullable("source_repo", SqlColType::Text),
            SqlTableCol::not_null("sha256", SqlColType::VarChar),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[],
    )
    .await?;

    if was_initialized {
        ensure_sql_columns(
            db,
            "libraries",
            &[
                SqlColumnSpec::text_nullable("settings"),
                SqlColumnSpec::text_nullable("localized_names"),
            ],
        )
        .await?;
        return Ok(CoreSchemaMigrationReport {
            bindings_table_created: !bindings_existed,
            plugins_table_created: !plugins_existed,
        });
    }

    Ok(CoreSchemaMigrationReport::default())
}

fn sqlite_db_path(url: &str) -> Option<&Path> {
    let rest = url.strip_prefix("sqlite:")?;
    if rest.starts_with(":memory:") {
        return None;
    }
    let clean = rest.split('?').next().unwrap_or(rest);
    let path_str = clean.strip_prefix("//").unwrap_or(clean);
    if path_str.is_empty() {
        None
    } else {
        Some(Path::new(path_str))
    }
}

pub fn ensure_sqlite_parent_dir(url: &str) -> DomainResult<()> {
    if let Some(parent) = sqlite_db_path(url).and_then(Path::parent)
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| {
            DomainError::Storage(format!(
                "failed to create sqlite parent directory '{}': {e}",
                parent.display()
            ))
        })?;
    }
    Ok(())
}

/// Applies production-grade SQLite engine PRAGMAs (WAL journal mode, NORMAL synchronous,
/// busy timeout, memory temp store, 64 MiB page cache, 256 MiB mmap, foreign keys).
/// No-op for non-SQLite backends.
pub async fn configure_sqlite_pragmas(db: &Db, database_url: &str) -> DomainResult<()> {
    if !matches!(db.dialect(), SqlDialect::Sqlite) {
        return Ok(());
    }

    let is_file_backed = sqlite_db_path(database_url).is_some();
    let mut pragmas: Vec<&'static str> = vec![
        "PRAGMA busy_timeout = 5000",
        "PRAGMA foreign_keys = ON",
        "PRAGMA temp_store = MEMORY",
        "PRAGMA cache_size = -64000",
    ];
    if is_file_backed {
        pragmas.push("PRAGMA journal_mode = WAL");
        pragmas.push("PRAGMA synchronous = NORMAL");
        pragmas.push("PRAGMA mmap_size = 268435456");
    }

    for stmt in pragmas {
        db.exec_raw_stmt(stmt)
            .await
            .map_err(|e| DomainError::Persistence(format!("failed to execute '{stmt}': {e}")))?;
    }
    Ok(())
}
