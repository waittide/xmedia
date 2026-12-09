pub(crate) mod models;
pub mod repositories;
pub mod sql;

use std::path::Path;

use toasty::Db;
use toasty::schema::{Model, ModelSet};
use tracing::info;

use crate::domain::error::{DomainError, DomainResult};
use models::{
    LibraryModel, MediaCommentModel, MediaDanmakuModel, MediaScrapeStateModel,
    OnlineLibraryItemModel, ScrapeReviewItemModel, SyncRecordModel, UserActivityDailyModel,
    UserMediaBindingModel, UserModel, UserPluginModel,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CoreSchemaMigrationReport {
    pub bindings_table_created: bool,
    pub plugins_table_created: bool,
}

pub fn register_core_models(set: &mut ModelSet) {
    <UserModel as Model>::register(set);
    <LibraryModel as Model>::register(set);
    <OnlineLibraryItemModel as Model>::register(set);
    <UserActivityDailyModel as Model>::register(set);
    <UserMediaBindingModel as Model>::register(set);
    <UserPluginModel as Model>::register(set);
    <SyncRecordModel as Model>::register(set);
    <MediaCommentModel as Model>::register(set);
    <MediaDanmakuModel as Model>::register(set);
    <ScrapeReviewItemModel as Model>::register(set);
    <MediaScrapeStateModel as Model>::register(set);
}

pub async fn is_core_schema_initialized(db: &mut Db) -> bool {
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

    pub const fn real_nullable(name: &'static str) -> Self {
        Self::new(name, "REAL", "DOUBLE PRECISION", "DOUBLE")
    }

    pub const fn uuid_nullable(name: &'static str) -> Self {
        Self::new(name, "BLOB", "UUID", "BINARY(16)")
    }

    fn definition_for(&self, dialect: Option<&toasty::Dialect>) -> &'static str {
        match dialect {
            Some(toasty::Dialect::Postgresql) => self.postgres_def,
            Some(toasty::Dialect::Mysql) => self.mysql_def,
            _ => self.sqlite_def,
        }
    }
}

/// Checks whether a SQL table exists without failing on missing newer columns.
pub async fn sql_table_exists(db: &mut Db, table: &str) -> bool {
    toasty::sql::query(format!("SELECT 1 FROM {table} LIMIT 1"))
        .exec(db)
        .await
        .is_ok()
}

/// Ensures every column in columns exists on an existing table, issuing
/// dialect-aware ALTER TABLE ADD COLUMN statements for any missing ones.
pub async fn ensure_sql_columns(
    db: &mut Db,
    table: &str,
    columns: &[SqlColumnSpec],
) -> DomainResult<usize> {
    let mut added = 0usize;
    for col in columns {
        let probe = format!("SELECT {} FROM {table} LIMIT 1", col.name);
        if toasty::sql::query(probe).exec(db).await.is_ok() {
            continue;
        }
        let col_def = col.definition_for(db.capability().sql.as_ref());
        let ddl = format!("ALTER TABLE {table} ADD COLUMN {} {col_def}", col.name);
        match toasty::sql::statement(ddl).exec(db).await {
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
pub async fn ensure_sql_index(
    db: &mut Db,
    index_name: &str,
    table_and_cols: &str,
) -> DomainResult<()> {
    if matches!(db.capability().sql, Some(toasty::Dialect::Mysql)) {
        let ddl = format!("CREATE INDEX {index_name} ON {table_and_cols}");
        if let Err(err) = toasty::sql::statement(ddl).exec(db).await {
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
    toasty::sql::statement(ddl).exec(db).await.map_err(|e| {
        DomainError::Persistence(format!("failed to ensure index {index_name}: {e}"))
    })?;
    Ok(())
}

/// Connects once with the supplied `ModelSet` and pushes all missing tables in a single pass.
pub async fn push_model_set(database_url: &str, label: &str, set: ModelSet) -> DomainResult<()> {
    let bootstrap = Db::builder()
        .models(set)
        .connect(database_url)
        .await
        .map_err(|e| DomainError::Persistence(format!("failed to connect {label} db: {e}")))?;
    bootstrap
        .push_schema()
        .await
        .map_err(|e| DomainError::Persistence(format!("failed to push {label} schema: {e}")))?;
    Ok(())
}

async fn collect_missing_core_tables(
    db: &mut Db,
) -> (ModelSet, Vec<&'static str>, CoreSchemaMigrationReport) {
    let mut report = CoreSchemaMigrationReport::default();
    let mut missing = ModelSet::new();
    let mut labels = Vec::new();

    if !sql_table_exists(db, "online_library_items").await {
        <OnlineLibraryItemModel as Model>::register(&mut missing);
        labels.push("online_library_items");
    }
    if !sql_table_exists(db, "user_activity_daily").await {
        <UserActivityDailyModel as Model>::register(&mut missing);
        labels.push("user_activity_daily");
    }
    if !sql_table_exists(db, "user_media_bindings").await {
        <UserMediaBindingModel as Model>::register(&mut missing);
        labels.push("user_media_bindings");
        report.bindings_table_created = true;
    }
    if !sql_table_exists(db, "user_plugins").await {
        <UserPluginModel as Model>::register(&mut missing);
        labels.push("user_plugins");
        report.plugins_table_created = true;
    }
    if !sql_table_exists(db, "sync_records").await {
        <SyncRecordModel as Model>::register(&mut missing);
        labels.push("sync_records");
    }
    if !sql_table_exists(db, "media_comments").await {
        <MediaCommentModel as Model>::register(&mut missing);
        labels.push("media_comments");
    }
    if !sql_table_exists(db, "media_danmaku").await {
        <MediaDanmakuModel as Model>::register(&mut missing);
        labels.push("media_danmaku");
    }
    if !sql_table_exists(db, "scrape_review_items").await {
        <ScrapeReviewItemModel as Model>::register(&mut missing);
        labels.push("scrape_review_items");
    }
    if !sql_table_exists(db, "media_scrape_states").await {
        <MediaScrapeStateModel as Model>::register(&mut missing);
        labels.push("media_scrape_states");
    }
    (missing, labels, report)
}

pub async fn ensure_core_schema(
    db: &mut Db,
    database_url: &str,
) -> DomainResult<CoreSchemaMigrationReport> {
    if !is_core_schema_initialized(db).await {
        info!("initializing core database schema via toasty");
        let mut set = ModelSet::new();
        register_core_models(&mut set);
        push_model_set(database_url, "core database", set).await?;
        return Ok(CoreSchemaMigrationReport::default());
    }

    let (missing, labels, report) = collect_missing_core_tables(db).await;
    if !labels.is_empty() {
        let joined = labels.join(", ");
        info!("migrating core tables ({joined}) via toasty");
        push_model_set(database_url, &joined, missing).await?;
    }
    ensure_sql_columns(
        db,
        "libraries",
        &[
            SqlColumnSpec::text_nullable("settings"),
            SqlColumnSpec::text_nullable("localized_names"),
        ],
    )
    .await?;
    Ok(report)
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
pub async fn configure_sqlite_pragmas(db: &mut Db, database_url: &str) -> DomainResult<()> {
    if !matches!(db.capability().sql, Some(toasty::Dialect::Sqlite)) {
        return Ok(());
    }

    let is_file_backed = sqlite_db_path(database_url).is_some();
    // Some SQLite PRAGMAs return the effective value row (requiring `sql::query`),
    // while others return no rows (requiring `sql::statement`).
    let mut pragmas: Vec<(&'static str, bool)> = vec![
        ("PRAGMA busy_timeout = 5000", true),
        ("PRAGMA foreign_keys = ON", false),
        ("PRAGMA temp_store = MEMORY", false),
        ("PRAGMA cache_size = -64000", false),
    ];
    if is_file_backed {
        pragmas.push(("PRAGMA journal_mode = WAL", true));
        pragmas.push(("PRAGMA synchronous = NORMAL", false));
        pragmas.push(("PRAGMA mmap_size = 268435456", true));
    }

    for (stmt, returns_rows) in pragmas {
        let res = if returns_rows {
            toasty::sql::query(stmt).exec(db).await.map(|_| ())
        } else {
            toasty::sql::statement(stmt).exec(db).await.map(|_| ())
        };
        res.map_err(|e| DomainError::Persistence(format!("failed to execute '{stmt}': {e}")))?;
    }
    Ok(())
}
