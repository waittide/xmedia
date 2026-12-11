use std::collections::HashMap;

use async_trait::async_trait;
use uuid::Uuid;

use crate::domain::error::{DomainError, DomainResult};
use crate::domain::interaction::{
    BatchAnchorCountsQuery, CommentAnchorType, CommentTargetQuery, DanmakuMode, DanmakuTargetQuery,
    InteractionRepository, InteractionTargetScope, MediaComment, MediaDanmaku, compute_item_hash,
    compute_target_hash,
};
use crate::domain::library::MediaKind;
use crate::domain::user::UserId;

use super::super::sql::{
    Db, SqlBuilder, SqlValue, row_fields, val_i64, val_opt_i64, val_opt_string, val_opt_uuid,
    val_string, val_timestamp, val_uuid,
};

const COMMENT_COLS: &str = "id, media_kind, target_scope, item_hash, target_hash, target_key, \
    sub_key, anchor_type, anchor_value, parent_id, reply_to_user_name, user_id, author_name, \
    content, created_at, updated_at";

const DANMAKU_COLS: &str = "id, media_kind, target_scope, item_hash, target_hash, target_key, \
    sub_key, anchor_ms, page_index, paragraph_index, mode, color, text, user_id, author_name, \
    created_at";

fn interaction_err(action: &str, e: impl std::fmt::Display) -> DomainError {
    DomainError::Persistence(format!("{action} media interaction failed: {e}"))
}

#[derive(Clone)]
pub struct SqlxInteractionRepository {
    db: Db,
}

impl SqlxInteractionRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    fn comment_from_row(row: &SqlValue) -> DomainResult<MediaComment> {
        let f = row_fields(row)?;
        if f.len() < 16 {
            return Err(DomainError::Persistence("short media_comments row".into()));
        }
        Ok(MediaComment {
            id: val_uuid(&f[0])?,
            media_kind: MediaKind::parse(&val_string(&f[1])?)?,
            target_scope: InteractionTargetScope::parse(&val_string(&f[2])?)?,
            target_key: val_string(&f[5])?,
            sub_key: val_string(&f[6])?,
            anchor_type: CommentAnchorType::parse(&val_string(&f[7])?)?,
            anchor_value: val_string(&f[8])?,
            parent_id: val_opt_uuid(&f[9])?,
            reply_to_user_name: val_opt_string(&f[10])?,
            user_id: UserId(val_uuid(&f[11])?),
            author_name: val_string(&f[12])?,
            content: val_string(&f[13])?,
            created_at: val_timestamp(&f[14])?,
            updated_at: val_timestamp(&f[15])?,
        })
    }

    fn danmaku_from_row(row: &SqlValue) -> DomainResult<MediaDanmaku> {
        let f = row_fields(row)?;
        if f.len() < 16 {
            return Err(DomainError::Persistence("short media_danmaku row".into()));
        }
        Ok(MediaDanmaku {
            id: val_uuid(&f[0])?,
            media_kind: MediaKind::parse(&val_string(&f[1])?)?,
            target_scope: InteractionTargetScope::parse(&val_string(&f[2])?)?,
            target_key: val_string(&f[5])?,
            sub_key: val_string(&f[6])?,
            anchor_ms: val_i64(&f[7])?,
            page_index: val_opt_i64(&f[8])?,
            paragraph_index: val_opt_i64(&f[9])?,
            mode: DanmakuMode::parse(&val_string(&f[10])?)?,
            color: val_string(&f[11])?,
            text: val_string(&f[12])?,
            user_id: UserId(val_uuid(&f[13])?),
            author_name: val_string(&f[14])?,
            created_at: val_timestamp(&f[15])?,
        })
    }
}

#[async_trait]
impl InteractionRepository for SqlxInteractionRepository {
    async fn list_comments(&self, query: &CommentTargetQuery) -> DomainResult<Vec<MediaComment>> {
        let mut b = SqlBuilder::new(&self.db);
        let rows = if let Some(sub) = query.sub_key.as_deref() {
            let hash =
                compute_target_hash(query.media_kind, query.target_scope, &query.target_key, sub);
            let p_hash = b.bind_str(hash);
            let p_kind = b.bind_str(query.media_kind.as_str());
            let p_scope = b.bind_str(query.target_scope.as_str());
            let p_tkey = b.bind_str(&query.target_key);
            let p_sub = b.bind_str(sub);
            b.exec_rows(
                format!(
                    "SELECT {COMMENT_COLS} FROM media_comments \
                     WHERE target_hash = {p_hash} AND media_kind = {p_kind} \
                     AND target_scope = {p_scope} AND target_key = {p_tkey} AND sub_key = {p_sub}"
                ),
                &self.db,
            )
            .await
            .map_err(|e| interaction_err("list comments by target", e))?
        } else {
            let hash = compute_item_hash(query.media_kind, query.target_scope, &query.target_key);
            let p_hash = b.bind_str(hash);
            let p_kind = b.bind_str(query.media_kind.as_str());
            let p_scope = b.bind_str(query.target_scope.as_str());
            let p_tkey = b.bind_str(&query.target_key);
            b.exec_rows(
                format!(
                    "SELECT {COMMENT_COLS} FROM media_comments \
                     WHERE item_hash = {p_hash} AND media_kind = {p_kind} \
                     AND target_scope = {p_scope} AND target_key = {p_tkey}"
                ),
                &self.db,
            )
            .await
            .map_err(|e| interaction_err("list comments by item", e))?
        };
        rows.iter().map(Self::comment_from_row).collect()
    }

    async fn batch_anchor_counts(
        &self,
        query: &BatchAnchorCountsQuery,
    ) -> DomainResult<HashMap<String, HashMap<String, usize>>> {
        let wanted_kind = query.media_kind.as_str();
        let wanted_scope = query.target_scope.as_str();
        let wanted_anchor = query.anchor_type.as_str();
        let mut out: HashMap<String, HashMap<String, usize>> = HashMap::new();
        for sub in &query.sub_keys {
            let hash =
                compute_target_hash(query.media_kind, query.target_scope, &query.target_key, sub);
            let mut b = SqlBuilder::new(&self.db);
            let p_hash = b.bind_str(hash);
            let p_kind = b.bind_str(wanted_kind);
            let p_scope = b.bind_str(wanted_scope);
            let p_tkey = b.bind_str(&query.target_key);
            let p_sub = b.bind_str(sub);
            let p_anchor = b.bind_str(wanted_anchor);
            let rows = b
                .exec_rows(
                    format!(
                        "SELECT anchor_value FROM media_comments \
                         WHERE target_hash = {p_hash} AND media_kind = {p_kind} \
                         AND target_scope = {p_scope} AND target_key = {p_tkey} \
                         AND sub_key = {p_sub} AND anchor_type = {p_anchor}"
                    ),
                    &self.db,
                )
                .await
                .map_err(|e| interaction_err("batch anchor counts", e))?;
            let mut counts: HashMap<String, usize> = HashMap::new();
            for row in &rows {
                let f = row_fields(row)?;
                if let Some(first) = f.first() {
                    let av = val_string(first)?;
                    if !av.is_empty() {
                        *counts.entry(av).or_insert(0) += 1;
                    }
                }
            }
            if !counts.is_empty() {
                out.insert(sub.clone(), counts);
            }
        }
        Ok(out)
    }

    async fn find_comment_by_id(&self, id: Uuid) -> DomainResult<Option<MediaComment>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id);
        let opt = b
            .exec_optional_row(
                format!("SELECT {COMMENT_COLS} FROM media_comments WHERE id = {p_id} LIMIT 1"),
                &self.db,
            )
            .await
            .map_err(|e| interaction_err("find comment", e))?;
        opt.as_ref().map(Self::comment_from_row).transpose()
    }

    async fn create_comment(&self, comment: &MediaComment) -> DomainResult<()> {
        let item_hash = compute_item_hash(
            comment.media_kind,
            comment.target_scope,
            &comment.target_key,
        );
        let target_hash = compute_target_hash(
            comment.media_kind,
            comment.target_scope,
            &comment.target_key,
            &comment.sub_key,
        );
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(comment.id);
        let p_mk = b.bind_str(comment.media_kind.as_str());
        let p_scope = b.bind_str(comment.target_scope.as_str());
        let p_ih = b.bind_str(item_hash);
        let p_th = b.bind_str(target_hash);
        let p_tkey = b.bind_str(&comment.target_key);
        let p_sub = b.bind_str(&comment.sub_key);
        let p_at = b.bind_str(comment.anchor_type.as_str());
        let p_av = b.bind_str(&comment.anchor_value);
        let p_pid = b.bind_opt_uuid(comment.parent_id);
        let p_rto = b.bind_opt_str(comment.reply_to_user_name.as_deref());
        let p_uid = b.bind_uuid(comment.user_id.0);
        let p_author = b.bind_str(&comment.author_name);
        let p_content = b.bind_str(&comment.content);
        let p_cre = b.bind_timestamp(comment.created_at);
        let p_upd = b.bind_timestamp(comment.updated_at);
        b.exec_stmt(
            format!(
                "INSERT INTO media_comments ({COMMENT_COLS}) VALUES \
                 ({p_id}, {p_mk}, {p_scope}, {p_ih}, {p_th}, {p_tkey}, {p_sub}, {p_at}, {p_av}, \
                  {p_pid}, {p_rto}, {p_uid}, {p_author}, {p_content}, {p_cre}, {p_upd})"
            ),
            &self.db,
        )
        .await
        .map_err(|e| interaction_err("create comment", e))?;
        Ok(())
    }

    async fn delete_comment_and_replies(&self, id: Uuid) -> DomainResult<()> {
        let mut b1 = SqlBuilder::new(&self.db);
        let p_pid = b1.bind_uuid(id);
        b1.exec_stmt(
            format!("DELETE FROM media_comments WHERE parent_id = {p_pid}"),
            &self.db,
        )
        .await
        .map_err(|e| interaction_err("delete child replies", e))?;

        let mut b2 = SqlBuilder::new(&self.db);
        let p_id = b2.bind_uuid(id);
        b2.exec_stmt(
            format!("DELETE FROM media_comments WHERE id = {p_id}"),
            &self.db,
        )
        .await
        .map_err(|e| interaction_err("delete comment", e))?;
        Ok(())
    }

    async fn list_danmaku(&self, query: &DanmakuTargetQuery) -> DomainResult<Vec<MediaDanmaku>> {
        let hash = compute_target_hash(
            query.media_kind,
            query.target_scope,
            &query.target_key,
            &query.sub_key,
        );
        let mut b = SqlBuilder::new(&self.db);
        let p_hash = b.bind_str(hash);
        let p_kind = b.bind_str(query.media_kind.as_str());
        let p_scope = b.bind_str(query.target_scope.as_str());
        let p_tkey = b.bind_str(&query.target_key);
        let p_sub = b.bind_str(&query.sub_key);
        let sql = if let Some(page) = query.page_index {
            let p_page = b.bind_i64(page);
            format!(
                "SELECT {DANMAKU_COLS} FROM media_danmaku \
                 WHERE target_hash = {p_hash} AND media_kind = {p_kind} \
                 AND target_scope = {p_scope} AND target_key = {p_tkey} \
                 AND sub_key = {p_sub} AND page_index = {p_page}"
            )
        } else {
            format!(
                "SELECT {DANMAKU_COLS} FROM media_danmaku \
                 WHERE target_hash = {p_hash} AND media_kind = {p_kind} \
                 AND target_scope = {p_scope} AND target_key = {p_tkey} \
                 AND sub_key = {p_sub}"
            )
        };
        let rows = b
            .exec_rows(sql, &self.db)
            .await
            .map_err(|e| interaction_err("list danmaku", e))?;
        rows.iter().map(Self::danmaku_from_row).collect()
    }

    async fn count_danmaku(&self, query: &DanmakuTargetQuery) -> DomainResult<usize> {
        let hash = compute_target_hash(
            query.media_kind,
            query.target_scope,
            &query.target_key,
            &query.sub_key,
        );
        let mut b = SqlBuilder::new(&self.db);
        let p_hash = b.bind_str(hash);
        let p_kind = b.bind_str(query.media_kind.as_str());
        let p_scope = b.bind_str(query.target_scope.as_str());
        let p_tkey = b.bind_str(&query.target_key);
        let p_sub = b.bind_str(&query.sub_key);
        let n = b
            .query_scalar_i64(
                format!(
                    "SELECT COUNT(*) FROM media_danmaku \
                     WHERE target_hash = {p_hash} AND media_kind = {p_kind} \
                     AND target_scope = {p_scope} AND target_key = {p_tkey} \
                     AND sub_key = {p_sub}"
                ),
                &self.db,
            )
            .await
            .map_err(|e| interaction_err("count danmaku", e))?;
        Ok(usize::try_from(n.max(0)).unwrap_or(0))
    }

    async fn find_danmaku_by_id(&self, id: Uuid) -> DomainResult<Option<MediaDanmaku>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id);
        let opt = b
            .exec_optional_row(
                format!("SELECT {DANMAKU_COLS} FROM media_danmaku WHERE id = {p_id} LIMIT 1"),
                &self.db,
            )
            .await
            .map_err(|e| interaction_err("find danmaku", e))?;
        opt.as_ref().map(Self::danmaku_from_row).transpose()
    }

    async fn create_danmaku(&self, item: &MediaDanmaku) -> DomainResult<()> {
        let item_hash = compute_item_hash(item.media_kind, item.target_scope, &item.target_key);
        let target_hash = compute_target_hash(
            item.media_kind,
            item.target_scope,
            &item.target_key,
            &item.sub_key,
        );
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(item.id);
        let p_mk = b.bind_str(item.media_kind.as_str());
        let p_scope = b.bind_str(item.target_scope.as_str());
        let p_ih = b.bind_str(item_hash);
        let p_th = b.bind_str(target_hash);
        let p_tkey = b.bind_str(&item.target_key);
        let p_sub = b.bind_str(&item.sub_key);
        let p_ms = b.bind_i64(item.anchor_ms);
        let p_page = b.bind_opt_i64(item.page_index);
        let p_para = b.bind_opt_i64(item.paragraph_index);
        let p_mode = b.bind_str(item.mode.as_str());
        let p_color = b.bind_str(&item.color);
        let p_text = b.bind_str(&item.text);
        let p_uid = b.bind_uuid(item.user_id.0);
        let p_author = b.bind_str(&item.author_name);
        let p_cre = b.bind_timestamp(item.created_at);
        b.exec_stmt(
            format!(
                "INSERT INTO media_danmaku ({DANMAKU_COLS}) VALUES \
                 ({p_id}, {p_mk}, {p_scope}, {p_ih}, {p_th}, {p_tkey}, {p_sub}, {p_ms}, \
                  {p_page}, {p_para}, {p_mode}, {p_color}, {p_text}, {p_uid}, {p_author}, {p_cre})"
            ),
            &self.db,
        )
        .await
        .map_err(|e| interaction_err("create danmaku", e))?;
        Ok(())
    }

    async fn delete_danmaku(&self, id: Uuid) -> DomainResult<()> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id);
        b.exec_stmt(
            format!("DELETE FROM media_danmaku WHERE id = {p_id}"),
            &self.db,
        )
        .await
        .map_err(|e| interaction_err("delete danmaku", e))?;
        Ok(())
    }

    async fn delete_all_by_user(&self, user_id: UserId) -> DomainResult<()> {
        // Clean up child replies pointing to any root comments authored by the deleted user
        // so no orphaned reply rows remain.
        let mut qb = SqlBuilder::new(&self.db);
        let p_uid = qb.bind_uuid(user_id.0);
        let roots = qb
            .exec_rows(
                format!(
                    "SELECT id FROM media_comments WHERE user_id = {p_uid} AND parent_id IS NULL"
                ),
                &self.db,
            )
            .await
            .map_err(|e| interaction_err("list user comments for purge", e))?;
        let mut root_ids = Vec::with_capacity(roots.len());
        for row in &roots {
            let f = row_fields(row)?;
            if let Some(first) = f.first() {
                root_ids.push(val_uuid(first)?);
            }
        }
        if !root_ids.is_empty() {
            let mut db_b = SqlBuilder::new(&self.db);
            let cond = db_b.bind_uuid_set("parent_id", root_ids.iter().copied(), root_ids.len());
            db_b.exec_stmt(format!("DELETE FROM media_comments WHERE {cond}"), &self.db)
                .await
                .map_err(|e| interaction_err("delete replies to purged user", e))?;
        }

        let mut b1 = SqlBuilder::new(&self.db);
        let p_uid = b1.bind_uuid(user_id.0);
        b1.exec_stmt(
            format!("DELETE FROM media_comments WHERE user_id = {p_uid}"),
            &self.db,
        )
        .await
        .map_err(|e| interaction_err("delete user comments", e))?;

        let mut b2 = SqlBuilder::new(&self.db);
        let p_uid = b2.bind_uuid(user_id.0);
        b2.exec_stmt(
            format!("DELETE FROM media_danmaku WHERE user_id = {p_uid}"),
            &self.db,
        )
        .await
        .map_err(|e| interaction_err("delete user danmaku", e))?;
        Ok(())
    }

    async fn delete_all_by_item(
        &self,
        media_kind: MediaKind,
        target_scope: InteractionTargetScope,
        target_key: &str,
    ) -> DomainResult<()> {
        let hash = compute_item_hash(media_kind, target_scope, target_key);
        let wanted_kind = media_kind.as_str();
        let wanted_scope = target_scope.as_str();

        let mut b1 = SqlBuilder::new(&self.db);
        let p_hash = b1.bind_str(&hash);
        let p_kind = b1.bind_str(wanted_kind);
        let p_scope = b1.bind_str(wanted_scope);
        let p_tkey = b1.bind_str(target_key);
        b1.exec_stmt(
            format!(
                "DELETE FROM media_comments \
                 WHERE item_hash = {p_hash} AND media_kind = {p_kind} \
                 AND target_scope = {p_scope} AND target_key = {p_tkey}"
            ),
            &self.db,
        )
        .await
        .map_err(|e| interaction_err("delete item comments", e))?;

        let mut b2 = SqlBuilder::new(&self.db);
        let p_hash = b2.bind_str(&hash);
        let p_kind = b2.bind_str(wanted_kind);
        let p_scope = b2.bind_str(wanted_scope);
        let p_tkey = b2.bind_str(target_key);
        b2.exec_stmt(
            format!(
                "DELETE FROM media_danmaku \
                 WHERE item_hash = {p_hash} AND media_kind = {p_kind} \
                 AND target_scope = {p_scope} AND target_key = {p_tkey}"
            ),
            &self.db,
        )
        .await
        .map_err(|e| interaction_err("delete item danmaku", e))?;
        Ok(())
    }
}
