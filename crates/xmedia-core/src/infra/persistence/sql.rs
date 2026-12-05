use std::collections::HashSet;

use jiff::Timestamp;
use toasty::stmt::Value;
use toasty::{Db, Dialect, SqlPlaceholder};
use uuid::Uuid;

use crate::domain::error::{DomainError, DomainResult};

const INLINE_UUID_IN_LIMIT: usize = 500;

/// Multi-dialect parameterized SQL builder compatible with SQLite, PostgreSQL, MySQL, and MariaDB.
pub struct SqlBuilder {
    dialect: Dialect,
    placeholder: SqlPlaceholder,
    params: Vec<Value>,
}

impl SqlBuilder {
    pub fn new(db: &Db) -> Self {
        let cap = db.capability();
        Self {
            dialect: cap.sql.unwrap_or(Dialect::Sqlite),
            placeholder: cap
                .sql_placeholder
                .unwrap_or(SqlPlaceholder::NumberedQuestionMark),
            params: Vec::new(),
        }
    }

    pub fn dialect(&self) -> Dialect {
        self.dialect
    }

    pub fn bind_val(&mut self, val: impl Into<Value>) -> String {
        self.params.push(val.into());
        let idx = self.params.len();
        match self.placeholder {
            SqlPlaceholder::NumberedQuestionMark => format!("?{idx}"),
            SqlPlaceholder::DollarNumber => format!("${idx}"),
            SqlPlaceholder::QuestionMark => "?".to_string(),
        }
    }

    pub fn bind_bool(&mut self, val: bool) -> String {
        self.bind_val(val)
    }

    pub fn not_missing(&mut self, col: &str) -> String {
        let p = self.bind_bool(false);
        format!("{col} = {p}")
    }

    pub fn bind_uuid(&mut self, id: Uuid) -> String {
        match self.dialect {
            Dialect::Sqlite => self.bind_val(id.as_bytes().to_vec()),
            Dialect::Postgresql | Dialect::Mysql | Dialect::MariaDb => self.bind_val(id),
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
            Dialect::Sqlite => {
                let hex_list: Vec<String> =
                    uuids.into_iter().map(|u| u.simple().to_string()).collect();
                let json_arr =
                    serde_json::to_string(&hex_list).unwrap_or_else(|_| "[]".to_string());
                let p = self.bind_val(json_arr);
                format!("{col} IN (SELECT unhex(value) FROM json_each({p}))")
            }
            Dialect::Postgresql => {
                let list = Value::List(uuids.into_iter().map(Value::Uuid).collect());
                let p = self.bind_val(list);
                format!("{col} = ANY({p})")
            }
            Dialect::Mysql | Dialect::MariaDb => {
                let placeholders: Vec<String> =
                    uuids.into_iter().map(|u| self.bind_uuid(u)).collect();
                format!("{col} IN ({})", placeholders.join(", "))
            }
        }
    }

    pub fn not_online_tracked_cond(&self, col: &str) -> String {
        match self.dialect {
            Dialect::Sqlite => {
                format!("COALESCE(json_extract({col}, '$.kind'), '') != 'online_tracked'")
            }
            Dialect::Postgresql => {
                format!("COALESCE({col}::jsonb ->> 'kind', '') != 'online_tracked'")
            }
            Dialect::Mysql | Dialect::MariaDb => format!(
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
                    Dialect::Postgresql => format!("STRPOS(LOWER({col}), {p}) > 0"),
                    Dialect::Sqlite | Dialect::Mysql | Dialect::MariaDb => {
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
            Dialect::Postgresql => format!("STRPOS({col}, {p}) > 0"),
            Dialect::Sqlite | Dialect::Mysql | Dialect::MariaDb => {
                format!("INSTR({col}, {p}) > 0")
            }
        }
    }

    pub fn random_order_sql(&self) -> &'static str {
        match self.dialect {
            Dialect::Mysql | Dialect::MariaDb => "RAND()",
            Dialect::Sqlite | Dialect::Postgresql => "RANDOM()",
        }
    }

    pub async fn exec_rows(self, sql: String, db: &mut Db) -> DomainResult<Vec<Value>> {
        let mut query = toasty::sql::query(sql);
        for param in self.params {
            query = query.bind(param);
        }
        query
            .exec(db)
            .await
            .map_err(|e| DomainError::Persistence(format!("database query error: {e}")))
    }

    pub async fn exec_stmt(self, sql: String, db: &mut Db) -> DomainResult<()> {
        let mut stmt = toasty::sql::statement(sql);
        for param in self.params {
            stmt = stmt.bind(param);
        }
        stmt.exec(db)
            .await
            .map_err(|e| DomainError::Persistence(format!("database statement error: {e}")))?;
        Ok(())
    }
}

pub fn row_fields(row: &Value) -> DomainResult<&[Value]> {
    match row {
        Value::Record(rec) => Ok(rec.as_slice()),
        other => Err(DomainError::Persistence(format!(
            "unexpected SQL row value: {other:?}"
        ))),
    }
}

pub fn val_uuid(val: &Value) -> DomainResult<Uuid> {
    match val {
        Value::Bytes(bytes) => Uuid::from_slice(bytes)
            .map_err(|e| DomainError::Persistence(format!("invalid SQLite UUID blob: {e}"))),
        Value::Uuid(u) => Ok(*u),
        Value::String(s) => Uuid::parse_str(s)
            .map_err(|e| DomainError::Persistence(format!("invalid SQLite UUID text: {e}"))),
        other => Err(DomainError::Persistence(format!(
            "expected UUID column, got {other:?}"
        ))),
    }
}

pub fn val_opt_uuid(val: &Value) -> DomainResult<Option<Uuid>> {
    match val {
        Value::Null => Ok(None),
        other => val_uuid(other).map(Some),
    }
}

pub fn val_i64(val: &Value) -> DomainResult<i64> {
    match val {
        Value::I64(v) => Ok(*v),
        Value::U64(v) => Ok(*v as i64),
        Value::I32(v) => Ok(i64::from(*v)),
        Value::U32(v) => Ok(i64::from(*v)),
        Value::I16(v) => Ok(i64::from(*v)),
        Value::U16(v) => Ok(i64::from(*v)),
        Value::I8(v) => Ok(i64::from(*v)),
        Value::U8(v) => Ok(i64::from(*v)),
        other => Err(DomainError::Persistence(format!(
            "expected integer column, got {other:?}"
        ))),
    }
}

pub fn val_opt_i64(val: &Value) -> DomainResult<Option<i64>> {
    match val {
        Value::Null => Ok(None),
        other => val_i64(other).map(Some),
    }
}

pub fn val_bool(val: &Value) -> DomainResult<bool> {
    match val {
        Value::Bool(b) => Ok(*b),
        other => val_i64(other).map(|n| n != 0).map_err(|_| {
            DomainError::Persistence(format!("expected boolean column, got {other:?}"))
        }),
    }
}

pub fn val_string(val: &Value) -> DomainResult<String> {
    match val {
        Value::String(s) => Ok(s.clone()),
        other => Err(DomainError::Persistence(format!(
            "expected text column, got {other:?}"
        ))),
    }
}

pub fn val_opt_string(val: &Value) -> DomainResult<Option<String>> {
    match val {
        Value::Null => Ok(None),
        other => val_string(other).map(Some),
    }
}

pub fn val_timestamp(val: &Value) -> DomainResult<Timestamp> {
    match val {
        Value::Timestamp(ts) => Ok(*ts),
        Value::DateTime(dt) => dt
            .to_zoned(jiff::tz::TimeZone::UTC)
            .map(|z| z.timestamp())
            .map_err(|e| DomainError::Persistence(format!("invalid datetime '{dt}': {e}"))),
        Value::String(s) => s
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

/// Removes `remove_ids` from a JSON array of UUID strings stored in `<table>.<json_col>`.
///
/// For small removal sets (`<= 16`), pre-filters rows in SQL using substring matching so
/// unaffected shelves are never fetched or deserialized.
pub async fn prune_json_uuid_shelf_column(
    db: &mut Db,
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
