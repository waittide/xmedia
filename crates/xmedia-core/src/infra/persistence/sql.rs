use std::collections::HashSet;
use std::str::FromStr;
use std::time::Duration;

use jiff::Timestamp;
use serde::Serialize;
use serde::de::DeserializeOwned;
use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteRow, SqliteSynchronous,
};
use sqlx::{AssertSqlSafe, Column, Row, SqlitePool, TypeInfo, ValueRef};
use uuid::Uuid;

use crate::domain::error::{DomainError, DomainResult};

#[cfg(feature = "db-mysql")]
use sqlx::MySqlPool;
#[cfg(feature = "db-mysql")]
use sqlx::mysql::{MySqlPoolOptions, MySqlRow};

#[cfg(feature = "db-postgres")]
use sqlx::PgPool;
#[cfg(feature = "db-postgres")]
use sqlx::postgres::{PgPoolOptions, PgRow};

const INLINE_UUID_IN_LIMIT: usize = 500;

/// Supported SQL database dialects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlDialect {
    Sqlite,
    Postgresql,
    Mysql,
}

/// Multi-backend connection pool wrapping concrete `sqlx` pools so BLOB/UUID/Bool/Array
/// bindings remain strongly typed without `sqlx::Any` type-mapping pitfalls.
#[derive(Clone)]
pub enum DbPool {
    Sqlite(SqlitePool),
    #[cfg(feature = "db-postgres")]
    Postgres(PgPool),
    #[cfg(feature = "db-mysql")]
    MySql(MySqlPool),
}

/// Cloneable multi-dialect database handle backed by `sqlx`.
#[derive(Clone)]
pub struct Db {
    pool: DbPool,
}

impl std::fmt::Debug for Db {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Db")
            .field("dialect", &self.dialect())
            .finish()
    }
}

impl Db {
    /// Connects to SQLite, PostgreSQL (`db-postgres`), or MySQL/MariaDB (`db-mysql`)
    /// based on the URL scheme.
    pub async fn connect(database_url: &str) -> DomainResult<Self> {
        let trimmed = database_url.trim();
        if trimmed.starts_with("sqlite:") {
            let is_memory = is_sqlite_memory_url(trimmed);
            let mut opts = SqliteConnectOptions::from_str(trimmed).map_err(|e| {
                DomainError::Persistence(format!("invalid SQLite database URL: {e}"))
            })?;
            opts = opts
                .create_if_missing(true)
                .busy_timeout(Duration::from_secs(5))
                .foreign_keys(true);
            if !is_memory {
                opts = opts
                    .journal_mode(SqliteJournalMode::Wal)
                    .synchronous(SqliteSynchronous::Normal);
            }
            let pool_opts = if is_memory {
                // Keep a single persistent connection so all queries share the same in-memory DB.
                SqlitePoolOptions::new()
                    .max_connections(1)
                    .idle_timeout(None)
                    .max_lifetime(None)
            } else {
                SqlitePoolOptions::new().max_connections(16)
            };
            let pool = pool_opts
                .connect_with(opts)
                .await
                .map_err(|e| DomainError::Persistence(format!("SQLite connection failed: {e}")))?;
            return Ok(Self {
                pool: DbPool::Sqlite(pool),
            });
        }

        if trimmed.starts_with("postgres://") || trimmed.starts_with("postgresql://") {
            #[cfg(feature = "db-postgres")]
            {
                let pool = PgPoolOptions::new()
                    .max_connections(16)
                    .connect(trimmed)
                    .await
                    .map_err(|e| {
                        DomainError::Persistence(format!("PostgreSQL connection failed: {e}"))
                    })?;
                return Ok(Self {
                    pool: DbPool::Postgres(pool),
                });
            }
            #[cfg(not(feature = "db-postgres"))]
            {
                return Err(DomainError::Persistence(
                    "PostgreSQL support is not enabled; rebuild with --features db-postgres".into(),
                ));
            }
        }

        if trimmed.starts_with("mysql://") || trimmed.starts_with("mariadb://") {
            #[cfg(feature = "db-mysql")]
            {
                let normalized = if let Some(rest) = trimmed.strip_prefix("mariadb://") {
                    format!("mysql://{rest}")
                } else {
                    trimmed.to_string()
                };
                let pool = MySqlPoolOptions::new()
                    .max_connections(16)
                    .connect(&normalized)
                    .await
                    .map_err(|e| {
                        DomainError::Persistence(format!("MySQL connection failed: {e}"))
                    })?;
                return Ok(Self {
                    pool: DbPool::MySql(pool),
                });
            }
            #[cfg(not(feature = "db-mysql"))]
            {
                return Err(DomainError::Persistence(
                    "MySQL support is not enabled; rebuild with --features db-mysql".into(),
                ));
            }
        }

        Err(DomainError::Persistence(format!(
            "unsupported database URL scheme: '{trimmed}' (expected sqlite:, postgres://, postgresql://, or mysql://)"
        )))
    }

    pub fn from_pool(pool: DbPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &DbPool {
        &self.pool
    }

    pub fn dialect(&self) -> SqlDialect {
        match &self.pool {
            DbPool::Sqlite(_) => SqlDialect::Sqlite,
            #[cfg(feature = "db-postgres")]
            DbPool::Postgres(_) => SqlDialect::Postgresql,
            #[cfg(feature = "db-mysql")]
            DbPool::MySql(_) => SqlDialect::Mysql,
        }
    }

    pub async fn close(&self) {
        match &self.pool {
            DbPool::Sqlite(p) => p.close().await,
            #[cfg(feature = "db-postgres")]
            DbPool::Postgres(p) => p.close().await,
            #[cfg(feature = "db-mysql")]
            DbPool::MySql(p) => p.close().await,
        }
    }

    /// Executes a parameterless SQL query and returns all rows decoded as `SqlValue::Record`.
    pub async fn exec_raw_query(&self, sql: &str) -> DomainResult<Vec<SqlValue>> {
        exec_query_params(self, sql, Vec::new()).await
    }

    /// Executes a parameterless SQL statement (DDL / PRAGMA / VACUUM) and returns rows affected.
    pub async fn exec_raw_stmt(&self, sql: &str) -> DomainResult<u64> {
        exec_stmt_params(self, sql, Vec::new()).await
    }

    /// Executes a sequence of parameterized statements atomically inside a single transaction.
    pub async fn exec_batch_in_tx(&self, stmts: Vec<(String, Vec<SqlValue>)>) -> DomainResult<()> {
        if stmts.is_empty() {
            return Ok(());
        }
        match &self.pool {
            DbPool::Sqlite(pool) => {
                let mut tx = pool.begin().await.map_err(|e| {
                    DomainError::Persistence(format!("begin SQLite transaction failed: {e}"))
                })?;
                for (sql, params) in stmts {
                    let mut q = sqlx::query(AssertSqlSafe(sql));
                    for p in params {
                        q = bind_sqlite_param(q, p)?;
                    }
                    q.execute(&mut *tx).await.map_err(|e| {
                        DomainError::Persistence(format!("database statement error: {e}"))
                    })?;
                }
                tx.commit().await.map_err(|e| {
                    DomainError::Persistence(format!("commit SQLite transaction failed: {e}"))
                })?;
                Ok(())
            }
            #[cfg(feature = "db-postgres")]
            DbPool::Postgres(pool) => {
                let mut tx = pool.begin().await.map_err(|e| {
                    DomainError::Persistence(format!("begin PostgreSQL transaction failed: {e}"))
                })?;
                for (sql, params) in stmts {
                    let mut q = sqlx::query(AssertSqlSafe(sql));
                    for p in params {
                        q = bind_pg_param(q, p)?;
                    }
                    q.execute(&mut *tx).await.map_err(|e| {
                        DomainError::Persistence(format!("database statement error: {e}"))
                    })?;
                }
                tx.commit().await.map_err(|e| {
                    DomainError::Persistence(format!("commit PostgreSQL transaction failed: {e}"))
                })?;
                Ok(())
            }
            #[cfg(feature = "db-mysql")]
            DbPool::MySql(pool) => {
                let mut tx = pool.begin().await.map_err(|e| {
                    DomainError::Persistence(format!("begin MySQL transaction failed: {e}"))
                })?;
                for (sql, params) in stmts {
                    let mut q = sqlx::query(AssertSqlSafe(sql));
                    for p in params {
                        q = bind_mysql_param(q, p)?;
                    }
                    q.execute(&mut *tx).await.map_err(|e| {
                        DomainError::Persistence(format!("database statement error: {e}"))
                    })?;
                }
                tx.commit().await.map_err(|e| {
                    DomainError::Persistence(format!("commit MySQL transaction failed: {e}"))
                })?;
                Ok(())
            }
        }
    }
}

fn is_sqlite_memory_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("sqlite:") else {
        return false;
    };
    let clean = rest.split('?').next().unwrap_or(rest);
    clean == ":memory:" || clean == "//:memory:"
}

/// Typed SQL NULL hint so PostgreSQL receives the expected column type on `NULL` binds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlNullType {
    Text,
    Int,
    Float,
    Bool,
    Bytes,
    Uuid,
}

/// Dialect-neutral SQL parameter & decoded row value.
#[derive(Debug, Clone, PartialEq)]
pub enum SqlValue {
    Null,
    TypedNull(SqlNullType),
    Bool(bool),
    I64(i64),
    F64(f64),
    String(String),
    Bytes(Vec<u8>),
    Uuid(Uuid),
    UuidList(Vec<Uuid>),
    Record(Vec<SqlValue>),
}

impl From<bool> for SqlValue {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}

impl From<i64> for SqlValue {
    fn from(v: i64) -> Self {
        Self::I64(v)
    }
}

impl From<i32> for SqlValue {
    fn from(v: i32) -> Self {
        Self::I64(i64::from(v))
    }
}

impl From<u32> for SqlValue {
    fn from(v: u32) -> Self {
        Self::I64(i64::from(v))
    }
}

impl From<u64> for SqlValue {
    fn from(v: u64) -> Self {
        Self::I64(v as i64)
    }
}

impl From<usize> for SqlValue {
    fn from(v: usize) -> Self {
        Self::I64(v as i64)
    }
}

impl From<f64> for SqlValue {
    fn from(v: f64) -> Self {
        Self::F64(v)
    }
}

impl From<f32> for SqlValue {
    fn from(v: f32) -> Self {
        Self::F64(f64::from(v))
    }
}

impl From<String> for SqlValue {
    fn from(v: String) -> Self {
        Self::String(v)
    }
}

impl From<&str> for SqlValue {
    fn from(v: &str) -> Self {
        Self::String(v.to_string())
    }
}

impl From<Vec<u8>> for SqlValue {
    fn from(v: Vec<u8>) -> Self {
        Self::Bytes(v)
    }
}

impl From<&[u8]> for SqlValue {
    fn from(v: &[u8]) -> Self {
        Self::Bytes(v.to_vec())
    }
}

impl From<Uuid> for SqlValue {
    fn from(v: Uuid) -> Self {
        Self::Uuid(v)
    }
}

impl From<Option<String>> for SqlValue {
    fn from(v: Option<String>) -> Self {
        match v {
            Some(s) => Self::String(s),
            None => Self::TypedNull(SqlNullType::Text),
        }
    }
}

impl From<Option<i64>> for SqlValue {
    fn from(v: Option<i64>) -> Self {
        match v {
            Some(n) => Self::I64(n),
            None => Self::TypedNull(SqlNullType::Int),
        }
    }
}

impl From<Option<f64>> for SqlValue {
    fn from(v: Option<f64>) -> Self {
        match v {
            Some(n) => Self::F64(n),
            None => Self::TypedNull(SqlNullType::Float),
        }
    }
}

impl From<Option<bool>> for SqlValue {
    fn from(v: Option<bool>) -> Self {
        match v {
            Some(b) => Self::Bool(b),
            None => Self::TypedNull(SqlNullType::Bool),
        }
    }
}

/// Multi-dialect parameterized SQL builder compatible with SQLite, PostgreSQL, MySQL, and MariaDB.
pub struct SqlBuilder {
    dialect: SqlDialect,
    params: Vec<SqlValue>,
}

impl SqlBuilder {
    pub fn new(db: &Db) -> Self {
        Self {
            dialect: db.dialect(),
            params: Vec::new(),
        }
    }

    pub fn for_dialect(dialect: SqlDialect) -> Self {
        Self {
            dialect,
            params: Vec::new(),
        }
    }

    pub fn dialect(&self) -> SqlDialect {
        self.dialect
    }

    pub fn into_params(self) -> Vec<SqlValue> {
        self.params
    }

    pub fn bind_val(&mut self, val: impl Into<SqlValue>) -> String {
        self.params.push(val.into());
        let idx = self.params.len();
        match self.dialect {
            SqlDialect::Sqlite => format!("?{idx}"),
            SqlDialect::Postgresql => format!("${idx}"),
            SqlDialect::Mysql => "?".to_string(),
        }
    }

    pub fn bind_bool(&mut self, val: bool) -> String {
        self.bind_val(val)
    }

    pub fn bind_opt_bool(&mut self, val: Option<bool>) -> String {
        self.bind_val(val)
    }

    pub fn bind_i64(&mut self, val: i64) -> String {
        self.bind_val(val)
    }

    pub fn bind_opt_i64(&mut self, val: Option<i64>) -> String {
        self.bind_val(val)
    }

    pub fn bind_f64(&mut self, val: f64) -> String {
        self.bind_val(val)
    }

    pub fn bind_opt_f64(&mut self, val: Option<f64>) -> String {
        self.bind_val(val)
    }

    pub fn bind_str(&mut self, val: impl Into<String>) -> String {
        self.bind_val(val.into())
    }

    pub fn bind_opt_str(&mut self, val: Option<&str>) -> String {
        match val {
            Some(s) => self.bind_val(s.to_string()),
            None => self.bind_val(SqlValue::TypedNull(SqlNullType::Text)),
        }
    }

    pub fn bind_timestamp(&mut self, ts: Timestamp) -> String {
        self.bind_val(ts.to_string())
    }

    pub fn bind_opt_timestamp(&mut self, ts: Option<Timestamp>) -> String {
        match ts {
            Some(t) => self.bind_val(t.to_string()),
            None => self.bind_val(SqlValue::TypedNull(SqlNullType::Text)),
        }
    }

    pub fn bind_json<T: Serialize>(&mut self, val: &T) -> DomainResult<String> {
        let s = serde_json::to_string(val)
            .map_err(|e| DomainError::Persistence(format!("JSON serialization failed: {e}")))?;
        Ok(self.bind_val(s))
    }

    pub fn bind_opt_json<T: Serialize>(&mut self, val: Option<&T>) -> DomainResult<String> {
        match val {
            Some(v) => self.bind_json(v),
            None => Ok(self.bind_val(SqlValue::TypedNull(SqlNullType::Text))),
        }
    }

    pub fn not_missing(&mut self, col: &str) -> String {
        let p = self.bind_bool(false);
        format!("{col} = {p}")
    }

    pub fn bind_uuid(&mut self, id: Uuid) -> String {
        match self.dialect {
            SqlDialect::Sqlite => self.bind_val(id.as_bytes().to_vec()),
            SqlDialect::Postgresql | SqlDialect::Mysql => self.bind_val(SqlValue::Uuid(id)),
        }
    }

    pub fn bind_opt_uuid(&mut self, id: Option<Uuid>) -> String {
        match id {
            Some(u) => self.bind_uuid(u),
            None => match self.dialect {
                SqlDialect::Sqlite | SqlDialect::Mysql => {
                    self.bind_val(SqlValue::TypedNull(SqlNullType::Bytes))
                }
                SqlDialect::Postgresql => self.bind_val(SqlValue::TypedNull(SqlNullType::Uuid)),
            },
        }
    }

    pub fn bind_uuid_set<I>(&mut self, col: &str, uuids: I, count: usize) -> String
    where
        I: IntoIterator<Item = Uuid>,
    {
        if count == 0 {
            return "1 = 0".to_string();
        }
        if count <= INLINE_UUID_IN_LIMIT {
            let placeholders: Vec<String> = uuids.into_iter().map(|u| self.bind_uuid(u)).collect();
            return format!("{col} IN ({})", placeholders.join(", "));
        }
        match self.dialect {
            SqlDialect::Sqlite => {
                let hex_list: Vec<String> =
                    uuids.into_iter().map(|u| u.simple().to_string()).collect();
                let json_arr =
                    serde_json::to_string(&hex_list).unwrap_or_else(|_| "[]".to_string());
                let p = self.bind_val(json_arr);
                format!("{col} IN (SELECT unhex(value) FROM json_each({p}))")
            }
            SqlDialect::Postgresql => {
                let list: Vec<Uuid> = uuids.into_iter().collect();
                let p = self.bind_val(SqlValue::UuidList(list));
                format!("{col} = ANY({p})")
            }
            SqlDialect::Mysql => {
                let placeholders: Vec<String> =
                    uuids.into_iter().map(|u| self.bind_uuid(u)).collect();
                format!("{col} IN ({})", placeholders.join(", "))
            }
        }
    }

    pub fn not_online_tracked_cond(&self, col: &str) -> String {
        match self.dialect {
            SqlDialect::Sqlite => {
                format!("COALESCE(json_extract({col}, '$.kind'), '') != 'online_tracked'")
            }
            SqlDialect::Postgresql => {
                format!("COALESCE({col}::jsonb ->> 'kind', '') != 'online_tracked'")
            }
            SqlDialect::Mysql => format!(
                "COALESCE(JSON_UNQUOTE(JSON_EXTRACT({col}, '$.kind')), '') != 'online_tracked'"
            ),
        }
    }

    pub fn contains_any_lower(&mut self, cols: &[&str], kw_lower: &str) -> String {
        let parts: Vec<String> = cols
            .iter()
            .map(|col| {
                let p = self.bind_val(kw_lower.to_string());
                match self.dialect {
                    SqlDialect::Postgresql => format!("STRPOS(LOWER({col}), {p}) > 0"),
                    SqlDialect::Sqlite | SqlDialect::Mysql => {
                        format!("INSTR(LOWER({col}), {p}) > 0")
                    }
                }
            })
            .collect();
        if parts.len() == 1 {
            parts.into_iter().next().unwrap_or_default()
        } else {
            format!("({})", parts.join(" OR "))
        }
    }

    pub fn contains_substr(&mut self, col: &str, needle: &str) -> String {
        let p = self.bind_val(needle.to_string());
        match self.dialect {
            SqlDialect::Postgresql => format!("STRPOS({col}, {p}) > 0"),
            SqlDialect::Sqlite | SqlDialect::Mysql => {
                format!("INSTR({col}, {p}) > 0")
            }
        }
    }

    pub fn random_order_sql(&self) -> &'static str {
        match self.dialect {
            SqlDialect::Mysql => "RAND()",
            SqlDialect::Sqlite | SqlDialect::Postgresql => "RANDOM()",
        }
    }

    pub async fn exec_rows(self, sql: String, db: &Db) -> DomainResult<Vec<SqlValue>> {
        exec_query_params(db, &sql, self.params).await
    }

    pub async fn exec_optional_row(self, sql: String, db: &Db) -> DomainResult<Option<SqlValue>> {
        let rows = exec_query_params(db, &sql, self.params).await?;
        Ok(rows.into_iter().next())
    }

    pub async fn query_scalar_i64(self, sql: String, db: &Db) -> DomainResult<i64> {
        let rows = exec_query_params(db, &sql, self.params).await?;
        let Some(first) = rows.first() else {
            return Ok(0);
        };
        let fields = row_fields(first)?;
        let Some(val) = fields.first() else {
            return Ok(0);
        };
        if matches!(val, SqlValue::Null | SqlValue::TypedNull(_)) {
            return Ok(0);
        }
        val_i64(val)
    }

    pub async fn exec_stmt(self, sql: String, db: &Db) -> DomainResult<()> {
        exec_stmt_params(db, &sql, self.params).await?;
        Ok(())
    }

    pub async fn exec_affected(self, sql: String, db: &Db) -> DomainResult<u64> {
        exec_stmt_params(db, &sql, self.params).await
    }
}

async fn exec_query_params(
    db: &Db,
    sql: &str,
    params: Vec<SqlValue>,
) -> DomainResult<Vec<SqlValue>> {
    match db.pool() {
        DbPool::Sqlite(pool) => {
            let mut q = sqlx::query(AssertSqlSafe(sql));
            for p in params {
                q = bind_sqlite_param(q, p)?;
            }
            let rows = q
                .fetch_all(pool)
                .await
                .map_err(|e| DomainError::Persistence(format!("database query error: {e}")))?;
            rows.iter().map(decode_sqlite_row).collect()
        }
        #[cfg(feature = "db-postgres")]
        DbPool::Postgres(pool) => {
            let mut q = sqlx::query(AssertSqlSafe(sql));
            for p in params {
                q = bind_pg_param(q, p)?;
            }
            let rows = q
                .fetch_all(pool)
                .await
                .map_err(|e| DomainError::Persistence(format!("database query error: {e}")))?;
            rows.iter().map(decode_pg_row).collect()
        }
        #[cfg(feature = "db-mysql")]
        DbPool::MySql(pool) => {
            let mut q = sqlx::query(AssertSqlSafe(sql));
            for p in params {
                q = bind_mysql_param(q, p)?;
            }
            let rows = q
                .fetch_all(pool)
                .await
                .map_err(|e| DomainError::Persistence(format!("database query error: {e}")))?;
            rows.iter().map(decode_mysql_row).collect()
        }
    }
}

async fn exec_stmt_params(db: &Db, sql: &str, params: Vec<SqlValue>) -> DomainResult<u64> {
    match db.pool() {
        DbPool::Sqlite(pool) => {
            let mut q = sqlx::query(AssertSqlSafe(sql));
            for p in params {
                q = bind_sqlite_param(q, p)?;
            }
            let res = q
                .execute(pool)
                .await
                .map_err(|e| DomainError::Persistence(format!("database statement error: {e}")))?;
            Ok(res.rows_affected())
        }
        #[cfg(feature = "db-postgres")]
        DbPool::Postgres(pool) => {
            let mut q = sqlx::query(AssertSqlSafe(sql));
            for p in params {
                q = bind_pg_param(q, p)?;
            }
            let res = q
                .execute(pool)
                .await
                .map_err(|e| DomainError::Persistence(format!("database statement error: {e}")))?;
            Ok(res.rows_affected())
        }
        #[cfg(feature = "db-mysql")]
        DbPool::MySql(pool) => {
            let mut q = sqlx::query(AssertSqlSafe(sql));
            for p in params {
                q = bind_mysql_param(q, p)?;
            }
            let res = q
                .execute(pool)
                .await
                .map_err(|e| DomainError::Persistence(format!("database statement error: {e}")))?;
            Ok(res.rows_affected())
        }
    }
}

fn bind_sqlite_param<'q>(
    q: sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments>,
    param: SqlValue,
) -> DomainResult<sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments>> {
    Ok(match param {
        SqlValue::Null | SqlValue::TypedNull(_) => q.bind(Option::<String>::None),
        SqlValue::Bool(b) => q.bind(b),
        SqlValue::I64(n) => q.bind(n),
        SqlValue::F64(f) => q.bind(f),
        SqlValue::String(s) => q.bind(s),
        SqlValue::Bytes(b) => q.bind(b),
        SqlValue::Uuid(u) => q.bind(u.as_bytes().to_vec()),
        SqlValue::UuidList(_) | SqlValue::Record(_) => {
            return Err(DomainError::Persistence(
                "unsupported composite parameter binding for SQLite".into(),
            ));
        }
    })
}

fn decode_sqlite_row(row: &SqliteRow) -> DomainResult<SqlValue> {
    let mut cols = Vec::with_capacity(row.len());
    for i in 0..row.len() {
        let raw = row
            .try_get_raw(i)
            .map_err(|e| DomainError::Persistence(format!("SQLite column decode error: {e}")))?;
        if raw.is_null() {
            cols.push(SqlValue::Null);
            continue;
        }
        let type_info = raw.type_info();
        let type_name = type_info.name();
        let val = match type_name {
            "NULL" => SqlValue::Null,
            "INTEGER" | "BOOLEAN" => SqlValue::I64(
                row.try_get::<i64, _>(i)
                    .map_err(|e| DomainError::Persistence(format!("SQLite i64 decode: {e}")))?,
            ),
            "REAL" => SqlValue::F64(
                row.try_get::<f64, _>(i)
                    .map_err(|e| DomainError::Persistence(format!("SQLite f64 decode: {e}")))?,
            ),
            "BLOB" => SqlValue::Bytes(
                row.try_get::<Vec<u8>, _>(i)
                    .map_err(|e| DomainError::Persistence(format!("SQLite blob decode: {e}")))?,
            ),
            "TEXT" | "DATE" | "TIME" | "DATETIME" => SqlValue::String(
                row.try_get::<String, _>(i)
                    .map_err(|e| DomainError::Persistence(format!("SQLite text decode: {e}")))?,
            ),
            _ => {
                if let Ok(s) = row.try_get::<String, _>(i) {
                    SqlValue::String(s)
                } else if let Ok(b) = row.try_get::<Vec<u8>, _>(i) {
                    SqlValue::Bytes(b)
                } else if let Ok(n) = row.try_get::<i64, _>(i) {
                    SqlValue::I64(n)
                } else {
                    return Err(DomainError::Persistence(format!(
                        "unsupported SQLite column '{}' type '{type_name}'",
                        row.column(i).name()
                    )));
                }
            }
        };
        cols.push(val);
    }
    Ok(SqlValue::Record(cols))
}

#[cfg(feature = "db-postgres")]
fn bind_pg_param<'q>(
    q: sqlx::query::Query<'q, sqlx::Postgres, sqlx::postgres::PgArguments>,
    param: SqlValue,
) -> DomainResult<sqlx::query::Query<'q, sqlx::Postgres, sqlx::postgres::PgArguments>> {
    Ok(match param {
        SqlValue::Null | SqlValue::TypedNull(SqlNullType::Text) => q.bind(Option::<String>::None),
        SqlValue::TypedNull(SqlNullType::Int) => q.bind(Option::<i64>::None),
        SqlValue::TypedNull(SqlNullType::Float) => q.bind(Option::<f64>::None),
        SqlValue::TypedNull(SqlNullType::Bool) => q.bind(Option::<bool>::None),
        SqlValue::TypedNull(SqlNullType::Bytes) => q.bind(Option::<Vec<u8>>::None),
        SqlValue::TypedNull(SqlNullType::Uuid) => q.bind(Option::<Uuid>::None),
        SqlValue::Bool(b) => q.bind(b),
        SqlValue::I64(n) => q.bind(n),
        SqlValue::F64(f) => q.bind(f),
        SqlValue::String(s) => q.bind(s),
        SqlValue::Bytes(b) => q.bind(b),
        SqlValue::Uuid(u) => q.bind(u),
        SqlValue::UuidList(list) => q.bind(list),
        SqlValue::Record(_) => {
            return Err(DomainError::Persistence(
                "unsupported record parameter binding for PostgreSQL".into(),
            ));
        }
    })
}

#[cfg(feature = "db-postgres")]
fn decode_pg_row(row: &PgRow) -> DomainResult<SqlValue> {
    let mut cols = Vec::with_capacity(row.len());
    for i in 0..row.len() {
        let raw = row.try_get_raw(i).map_err(|e| {
            DomainError::Persistence(format!("PostgreSQL column decode error: {e}"))
        })?;
        if raw.is_null() {
            cols.push(SqlValue::Null);
            continue;
        }
        let type_info = raw.type_info();
        let type_name = type_info.name();
        let val =
            match type_name {
                "BOOL" => SqlValue::Bool(row.try_get::<bool, _>(i).map_err(|e| {
                    DomainError::Persistence(format!("PostgreSQL bool decode: {e}"))
                })?),
                "INT2" => SqlValue::I64(i64::from(row.try_get::<i16, _>(i).map_err(|e| {
                    DomainError::Persistence(format!("PostgreSQL i16 decode: {e}"))
                })?)),
                "INT4" => SqlValue::I64(i64::from(row.try_get::<i32, _>(i).map_err(|e| {
                    DomainError::Persistence(format!("PostgreSQL i32 decode: {e}"))
                })?)),
                "INT8" => SqlValue::I64(row.try_get::<i64, _>(i).map_err(|e| {
                    DomainError::Persistence(format!("PostgreSQL i64 decode: {e}"))
                })?),
                "FLOAT4" => SqlValue::F64(f64::from(row.try_get::<f32, _>(i).map_err(|e| {
                    DomainError::Persistence(format!("PostgreSQL f32 decode: {e}"))
                })?)),
                "FLOAT8" => SqlValue::F64(row.try_get::<f64, _>(i).map_err(|e| {
                    DomainError::Persistence(format!("PostgreSQL f64 decode: {e}"))
                })?),
                "UUID" => SqlValue::Uuid(row.try_get::<Uuid, _>(i).map_err(|e| {
                    DomainError::Persistence(format!("PostgreSQL uuid decode: {e}"))
                })?),
                "BYTEA" => SqlValue::Bytes(row.try_get::<Vec<u8>, _>(i).map_err(|e| {
                    DomainError::Persistence(format!("PostgreSQL bytea decode: {e}"))
                })?),
                "TEXT" | "VARCHAR" | "BPCHAR" | "NAME" | "CHAR" | "UNKNOWN" => {
                    SqlValue::String(row.try_get::<String, _>(i).map_err(|e| {
                        DomainError::Persistence(format!("PostgreSQL text decode: {e}"))
                    })?)
                }
                _ => {
                    if let Ok(s) = row.try_get::<String, _>(i) {
                        SqlValue::String(s)
                    } else if let Ok(b) = row.try_get::<Vec<u8>, _>(i) {
                        SqlValue::Bytes(b)
                    } else {
                        return Err(DomainError::Persistence(format!(
                            "unsupported PostgreSQL column '{}' type '{type_name}'",
                            row.column(i).name()
                        )));
                    }
                }
            };
        cols.push(val);
    }
    Ok(SqlValue::Record(cols))
}

#[cfg(feature = "db-mysql")]
fn bind_mysql_param<'q>(
    q: sqlx::query::Query<'q, sqlx::MySql, sqlx::mysql::MySqlArguments>,
    param: SqlValue,
) -> DomainResult<sqlx::query::Query<'q, sqlx::MySql, sqlx::mysql::MySqlArguments>> {
    Ok(match param {
        SqlValue::Null | SqlValue::TypedNull(_) => q.bind(Option::<String>::None),
        SqlValue::Bool(b) => q.bind(b),
        SqlValue::I64(n) => q.bind(n),
        SqlValue::F64(f) => q.bind(f),
        SqlValue::String(s) => q.bind(s),
        SqlValue::Bytes(b) => q.bind(b),
        SqlValue::Uuid(u) => q.bind(u),
        SqlValue::UuidList(_) | SqlValue::Record(_) => {
            return Err(DomainError::Persistence(
                "unsupported composite parameter binding for MySQL".into(),
            ));
        }
    })
}

#[cfg(feature = "db-mysql")]
fn decode_mysql_row(row: &MySqlRow) -> DomainResult<SqlValue> {
    let mut cols = Vec::with_capacity(row.len());
    for i in 0..row.len() {
        let raw = row
            .try_get_raw(i)
            .map_err(|e| DomainError::Persistence(format!("MySQL column decode error: {e}")))?;
        if raw.is_null() {
            cols.push(SqlValue::Null);
            continue;
        }
        let type_info = raw.type_info();
        let type_name = type_info.name();
        let val = match type_name {
            "BOOLEAN" => SqlValue::Bool(
                row.try_get::<bool, _>(i)
                    .map_err(|e| DomainError::Persistence(format!("MySQL bool decode: {e}")))?,
            ),
            "TINYINT" => {
                SqlValue::I64(i64::from(row.try_get::<i8, _>(i).map_err(|e| {
                    DomainError::Persistence(format!("MySQL i8 decode: {e}"))
                })?))
            }
            "TINYINT UNSIGNED" => {
                SqlValue::I64(i64::from(row.try_get::<u8, _>(i).map_err(|e| {
                    DomainError::Persistence(format!("MySQL u8 decode: {e}"))
                })?))
            }
            "SMALLINT" => {
                SqlValue::I64(i64::from(row.try_get::<i16, _>(i).map_err(|e| {
                    DomainError::Persistence(format!("MySQL i16 decode: {e}"))
                })?))
            }
            "SMALLINT UNSIGNED" => {
                SqlValue::I64(i64::from(row.try_get::<u16, _>(i).map_err(|e| {
                    DomainError::Persistence(format!("MySQL u16 decode: {e}"))
                })?))
            }
            "INT" => {
                SqlValue::I64(i64::from(row.try_get::<i32, _>(i).map_err(|e| {
                    DomainError::Persistence(format!("MySQL i32 decode: {e}"))
                })?))
            }
            "INT UNSIGNED" => {
                SqlValue::I64(i64::from(row.try_get::<u32, _>(i).map_err(|e| {
                    DomainError::Persistence(format!("MySQL u32 decode: {e}"))
                })?))
            }
            "BIGINT" => SqlValue::I64(
                row.try_get::<i64, _>(i)
                    .map_err(|e| DomainError::Persistence(format!("MySQL i64 decode: {e}")))?,
            ),
            "BIGINT UNSIGNED" => SqlValue::I64(
                row.try_get::<u64, _>(i)
                    .map_err(|e| DomainError::Persistence(format!("MySQL u64 decode: {e}")))?
                    as i64,
            ),
            "FLOAT" => {
                SqlValue::F64(f64::from(row.try_get::<f32, _>(i).map_err(|e| {
                    DomainError::Persistence(format!("MySQL f32 decode: {e}"))
                })?))
            }
            "DOUBLE" => SqlValue::F64(
                row.try_get::<f64, _>(i)
                    .map_err(|e| DomainError::Persistence(format!("MySQL f64 decode: {e}")))?,
            ),
            "BINARY" | "VARBINARY" | "BLOB" | "TINYBLOB" | "MEDIUMBLOB" | "LONGBLOB" => {
                SqlValue::Bytes(
                    row.try_get::<Vec<u8>, _>(i)
                        .map_err(|e| DomainError::Persistence(format!("MySQL blob decode: {e}")))?,
                )
            }
            "CHAR" | "VARCHAR" | "TEXT" | "TINYTEXT" | "MEDIUMTEXT" | "LONGTEXT" | "ENUM"
            | "SET" | "JSON" => SqlValue::String(
                row.try_get::<String, _>(i)
                    .map_err(|e| DomainError::Persistence(format!("MySQL text decode: {e}")))?,
            ),
            _ => {
                if let Ok(s) = row.try_get::<String, _>(i) {
                    SqlValue::String(s)
                } else if let Ok(b) = row.try_get::<Vec<u8>, _>(i) {
                    SqlValue::Bytes(b)
                } else {
                    return Err(DomainError::Persistence(format!(
                        "unsupported MySQL column '{}' type '{type_name}'",
                        row.column(i).name()
                    )));
                }
            }
        };
        cols.push(val);
    }
    Ok(SqlValue::Record(cols))
}

pub fn row_fields(row: &SqlValue) -> DomainResult<&[SqlValue]> {
    match row {
        SqlValue::Record(rec) => Ok(rec.as_slice()),
        other => Err(DomainError::Persistence(format!(
            "unexpected SQL row value: {other:?}"
        ))),
    }
}

pub fn val_uuid(val: &SqlValue) -> DomainResult<Uuid> {
    match val {
        SqlValue::Bytes(bytes) => Uuid::from_slice(bytes)
            .map_err(|e| DomainError::Persistence(format!("invalid SQL UUID blob: {e}"))),
        SqlValue::Uuid(u) => Ok(*u),
        SqlValue::String(s) => Uuid::parse_str(s)
            .map_err(|e| DomainError::Persistence(format!("invalid SQL UUID text: {e}"))),
        other => Err(DomainError::Persistence(format!(
            "expected UUID column, got {other:?}"
        ))),
    }
}

pub fn val_opt_uuid(val: &SqlValue) -> DomainResult<Option<Uuid>> {
    match val {
        SqlValue::Null | SqlValue::TypedNull(_) => Ok(None),
        other => val_uuid(other).map(Some),
    }
}

pub fn val_i64(val: &SqlValue) -> DomainResult<i64> {
    match val {
        SqlValue::I64(v) => Ok(*v),
        SqlValue::Bool(b) => Ok(i64::from(*b)),
        other => Err(DomainError::Persistence(format!(
            "expected integer column, got {other:?}"
        ))),
    }
}

pub fn val_opt_i64(val: &SqlValue) -> DomainResult<Option<i64>> {
    match val {
        SqlValue::Null | SqlValue::TypedNull(_) => Ok(None),
        other => val_i64(other).map(Some),
    }
}

pub fn val_f64(val: &SqlValue) -> DomainResult<f64> {
    match val {
        SqlValue::F64(v) => Ok(*v),
        SqlValue::I64(v) => Ok(*v as f64),
        other => Err(DomainError::Persistence(format!(
            "expected float column, got {other:?}"
        ))),
    }
}

pub fn val_opt_f64(val: &SqlValue) -> DomainResult<Option<f64>> {
    match val {
        SqlValue::Null | SqlValue::TypedNull(_) => Ok(None),
        other => val_f64(other).map(Some),
    }
}

pub fn val_bool(val: &SqlValue) -> DomainResult<bool> {
    match val {
        SqlValue::Bool(b) => Ok(*b),
        other => val_i64(other).map(|n| n != 0).map_err(|_| {
            DomainError::Persistence(format!("expected boolean column, got {other:?}"))
        }),
    }
}

pub fn val_opt_bool(val: &SqlValue) -> DomainResult<Option<bool>> {
    match val {
        SqlValue::Null | SqlValue::TypedNull(_) => Ok(None),
        other => val_bool(other).map(Some),
    }
}

pub fn val_string(val: &SqlValue) -> DomainResult<String> {
    match val {
        SqlValue::String(s) => Ok(s.clone()),
        other => Err(DomainError::Persistence(format!(
            "expected text column, got {other:?}"
        ))),
    }
}

pub fn val_opt_string(val: &SqlValue) -> DomainResult<Option<String>> {
    match val {
        SqlValue::Null | SqlValue::TypedNull(_) => Ok(None),
        other => val_string(other).map(Some),
    }
}

pub fn val_timestamp(val: &SqlValue) -> DomainResult<Timestamp> {
    match val {
        SqlValue::String(s) => s
            .parse::<Timestamp>()
            .or_else(|_| {
                s.parse::<jiff::civil::DateTime>()
                    .and_then(|dt| dt.to_zoned(jiff::tz::TimeZone::UTC))
                    .map(|z| z.timestamp())
            })
            .map_err(|e| DomainError::Persistence(format!("invalid SQL timestamp '{s}': {e}"))),
        other => Err(DomainError::Persistence(format!(
            "expected timestamp column, got {other:?}"
        ))),
    }
}

pub fn val_opt_timestamp(val: &SqlValue) -> DomainResult<Option<Timestamp>> {
    match val {
        SqlValue::Null | SqlValue::TypedNull(_) => Ok(None),
        other => val_timestamp(other).map(Some),
    }
}

pub fn val_json<T: DeserializeOwned>(val: &SqlValue) -> DomainResult<T> {
    let raw = val_string(val)?;
    serde_json::from_str(&raw)
        .map_err(|e| DomainError::Persistence(format!("invalid JSON column value: {e}")))
}

pub fn val_opt_json<T: DeserializeOwned>(val: &SqlValue) -> DomainResult<Option<T>> {
    match val {
        SqlValue::Null | SqlValue::TypedNull(_) => Ok(None),
        other => val_json(other).map(Some),
    }
}

/// Removes `remove_ids` from a JSON array of UUID strings stored in `<table>.<json_col>`.
///
/// For small removal sets (`<= 16`), pre-filters rows in SQL using substring matching so
/// unaffected shelves are never fetched or deserialized.
pub async fn prune_json_uuid_shelf_column(
    db: &Db,
    table: &str,
    json_col: &str,
    remove_ids: &[Uuid],
) -> DomainResult<()> {
    if remove_ids.is_empty() {
        return Ok(());
    }
    let remove_set: HashSet<Uuid> = remove_ids.iter().copied().collect();

    let mut qb = SqlBuilder::new(db);
    let sql = if remove_set.len() <= 16 {
        let conds: Vec<String> = remove_set
            .iter()
            .map(|id| qb.contains_substr(json_col, &id.to_string()))
            .collect();
        format!(
            "SELECT id, {json_col} FROM {table} WHERE {}",
            conds.join(" OR ")
        )
    } else {
        format!("SELECT id, {json_col} FROM {table}")
    };

    let rows = qb.exec_rows(sql, db).await?;
    let now = Timestamp::now();
    for row in rows {
        let fields = row_fields(&row)?;
        if fields.len() < 2 {
            continue;
        }
        let shelf_id = val_uuid(&fields[0])?;
        let raw_json = val_string(&fields[1])?;
        let ids: Vec<Uuid> = serde_json::from_str(&raw_json).unwrap_or_default();
        if !ids.iter().any(|id| remove_set.contains(id)) {
            continue;
        }
        let filtered: Vec<Uuid> = ids
            .into_iter()
            .filter(|id| !remove_set.contains(id))
            .collect();
        let new_json = serde_json::to_string(&filtered).map_err(|e| {
            DomainError::Persistence(format!("failed serializing pruned shelf json: {e}"))
        })?;
        let mut ub = SqlBuilder::new(db);
        let p_json = ub.bind_val(new_json);
        let p_ts = ub.bind_val(now.to_string());
        let p_id = ub.bind_uuid(shelf_id);
        let update_sql = format!(
            "UPDATE {table} SET {json_col} = {p_json}, updated_at = {p_ts} WHERE id = {p_id}"
        );
        ub.exec_stmt(update_sql, db).await?;
    }
    Ok(())
}
