use async_trait::async_trait;
use toasty::Db;
use uuid::Uuid;

use crate::domain::error::{DomainError, DomainResult};
use std::collections::HashMap;

use crate::domain::interaction::{
    BatchAnchorCountsQuery, CommentAnchorType, CommentTargetQuery, DanmakuMode, DanmakuTargetQuery,
    InteractionRepository, InteractionTargetScope, MediaComment, MediaDanmaku, compute_item_hash,
    compute_target_hash,
};
use crate::domain::library::MediaKind;
use crate::domain::user::UserId;

use super::super::models::{MediaCommentModel, MediaDanmakuModel};

fn interaction_err(action: &str, e: impl std::fmt::Display) -> DomainError {
    DomainError::Persistence(format!("{action} media interaction failed: {e}"))
}

#[derive(Clone)]
pub struct ToastyInteractionRepository {
    db: Db,
}

impl ToastyInteractionRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    fn comment_to_domain(m: MediaCommentModel) -> DomainResult<MediaComment> {
        Ok(MediaComment {
            id: m.id,
            media_kind: MediaKind::parse(&m.media_kind)?,
            target_scope: InteractionTargetScope::parse(&m.target_scope)?,
            target_key: m.target_key,
            sub_key: m.sub_key,
            anchor_type: CommentAnchorType::parse(&m.anchor_type)?,
            anchor_value: m.anchor_value,
            parent_id: m.parent_id,
            reply_to_user_name: m.reply_to_user_name,
            user_id: UserId(m.user_id),
            author_name: m.author_name,
            content: m.content,
            created_at: m.created_at,
            updated_at: m.updated_at,
        })
    }

    fn danmaku_to_domain(m: MediaDanmakuModel) -> DomainResult<MediaDanmaku> {
        Ok(MediaDanmaku {
            id: m.id,
            media_kind: MediaKind::parse(&m.media_kind)?,
            target_scope: InteractionTargetScope::parse(&m.target_scope)?,
            target_key: m.target_key,
            sub_key: m.sub_key,
            anchor_ms: m.anchor_ms,
            page_index: m.page_index,
            paragraph_index: m.paragraph_index,
            mode: DanmakuMode::parse(&m.mode)?,
            color: m.color,
            text: m.text,
            user_id: UserId(m.user_id),
            author_name: m.author_name,
            created_at: m.created_at,
        })
    }
}

#[async_trait]
impl InteractionRepository for ToastyInteractionRepository {
    async fn list_comments(&self, query: &CommentTargetQuery) -> DomainResult<Vec<MediaComment>> {
        let mut db = self.db.clone();
        let rows = if let Some(sub) = query.sub_key.as_deref() {
            let hash =
                compute_target_hash(query.media_kind, query.target_scope, &query.target_key, sub);
            MediaCommentModel::filter_by_target_hash(hash)
                .exec(&mut db)
                .await
                .map_err(|e| interaction_err("list comments by target", e))?
        } else {
            let hash = compute_item_hash(query.media_kind, query.target_scope, &query.target_key);
            MediaCommentModel::filter_by_item_hash(hash)
                .exec(&mut db)
                .await
                .map_err(|e| interaction_err("list comments by item", e))?
        };
        let wanted_kind = query.media_kind.as_str();
        let wanted_scope = query.target_scope.as_str();
        rows.into_iter()
            .filter(|m| {
                m.media_kind == wanted_kind
                    && m.target_scope == wanted_scope
                    && m.target_key == query.target_key
                    && query.sub_key.as_deref().is_none_or(|sub| m.sub_key == sub)
            })
            .map(Self::comment_to_domain)
            .collect()
    }

    async fn batch_anchor_counts(
        &self,
        query: &BatchAnchorCountsQuery,
    ) -> DomainResult<HashMap<String, HashMap<String, usize>>> {
        let mut db = self.db.clone();
        let wanted_kind = query.media_kind.as_str();
        let wanted_scope = query.target_scope.as_str();
        let wanted_anchor = query.anchor_type.as_str();
        let mut out: HashMap<String, HashMap<String, usize>> = HashMap::new();
        for sub in &query.sub_keys {
            let hash =
                compute_target_hash(query.media_kind, query.target_scope, &query.target_key, sub);
            let rows = MediaCommentModel::filter_by_target_hash(hash)
                .exec(&mut db)
                .await
                .map_err(|e| interaction_err("batch anchor counts", e))?;
            let mut counts: HashMap<String, usize> = HashMap::new();
            for m in rows {
                if m.media_kind == wanted_kind
                    && m.target_scope == wanted_scope
                    && m.target_key == query.target_key
                    && m.sub_key == *sub
                    && m.anchor_type == wanted_anchor
                    && !m.anchor_value.is_empty()
                {
                    *counts.entry(m.anchor_value).or_insert(0) += 1;
                }
            }
            if !counts.is_empty() {
                out.insert(sub.clone(), counts);
            }
        }
        Ok(out)
    }

    async fn find_comment_by_id(&self, id: Uuid) -> DomainResult<Option<MediaComment>> {
        let mut db = self.db.clone();
        let row = MediaCommentModel::filter_by_id(id)
            .first()
            .exec(&mut db)
            .await
            .map_err(|e| interaction_err("find comment", e))?;
        row.map(Self::comment_to_domain).transpose()
    }

    async fn create_comment(&self, comment: &MediaComment) -> DomainResult<()> {
        let mut db = self.db.clone();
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
        toasty::create!(MediaCommentModel {
            id: comment.id,
            media_kind: comment.media_kind.as_str().to_string(),
            target_scope: comment.target_scope.as_str().to_string(),
            item_hash,
            target_hash,
            target_key: comment.target_key.clone(),
            sub_key: comment.sub_key.clone(),
            anchor_type: comment.anchor_type.as_str().to_string(),
            anchor_value: comment.anchor_value.clone(),
            parent_id: comment.parent_id,
            reply_to_user_name: comment.reply_to_user_name.clone(),
            user_id: comment.user_id.0,
            author_name: comment.author_name.clone(),
            content: comment.content.clone(),
            created_at: comment.created_at,
            updated_at: comment.updated_at,
        })
        .exec(&mut db)
        .await
        .map_err(|e| interaction_err("create comment", e))?;
        Ok(())
    }

    async fn delete_comment_and_replies(&self, id: Uuid) -> DomainResult<()> {
        let mut db = self.db.clone();
        MediaCommentModel::filter_by_parent_id(Some(id))
            .delete()
            .exec(&mut db)
            .await
            .map_err(|e| interaction_err("delete child replies", e))?;
        MediaCommentModel::filter_by_id(id)
            .delete()
            .exec(&mut db)
            .await
            .map_err(|e| interaction_err("delete comment", e))?;
        Ok(())
    }

    async fn list_danmaku(&self, query: &DanmakuTargetQuery) -> DomainResult<Vec<MediaDanmaku>> {
        let mut db = self.db.clone();
        let hash = compute_target_hash(
            query.media_kind,
            query.target_scope,
            &query.target_key,
            &query.sub_key,
        );
        let rows = MediaDanmakuModel::filter_by_target_hash(hash)
            .exec(&mut db)
            .await
            .map_err(|e| interaction_err("list danmaku", e))?;
        let wanted_kind = query.media_kind.as_str();
        let wanted_scope = query.target_scope.as_str();
        rows.into_iter()
            .filter(|m| {
                m.media_kind == wanted_kind
                    && m.target_scope == wanted_scope
                    && m.target_key == query.target_key
                    && m.sub_key == query.sub_key
                    && query
                        .page_index
                        .is_none_or(|wanted_page| m.page_index == Some(wanted_page))
            })
            .map(Self::danmaku_to_domain)
            .collect()
    }

    async fn count_danmaku(&self, query: &DanmakuTargetQuery) -> DomainResult<usize> {
        let mut db = self.db.clone();
        let hash = compute_target_hash(
            query.media_kind,
            query.target_scope,
            &query.target_key,
            &query.sub_key,
        );
        let rows = MediaDanmakuModel::filter_by_target_hash(hash)
            .exec(&mut db)
            .await
            .map_err(|e| interaction_err("count danmaku", e))?;
        let wanted_kind = query.media_kind.as_str();
        let wanted_scope = query.target_scope.as_str();
        Ok(rows
            .into_iter()
            .filter(|m| {
                m.media_kind == wanted_kind
                    && m.target_scope == wanted_scope
                    && m.target_key == query.target_key
                    && m.sub_key == query.sub_key
            })
            .count())
    }

    async fn find_danmaku_by_id(&self, id: Uuid) -> DomainResult<Option<MediaDanmaku>> {
        let mut db = self.db.clone();
        let row = MediaDanmakuModel::filter_by_id(id)
            .first()
            .exec(&mut db)
            .await
            .map_err(|e| interaction_err("find danmaku", e))?;
        row.map(Self::danmaku_to_domain).transpose()
    }

    async fn create_danmaku(&self, item: &MediaDanmaku) -> DomainResult<()> {
        let mut db = self.db.clone();
        let item_hash = compute_item_hash(item.media_kind, item.target_scope, &item.target_key);
        let target_hash = compute_target_hash(
            item.media_kind,
            item.target_scope,
            &item.target_key,
            &item.sub_key,
        );
        toasty::create!(MediaDanmakuModel {
            id: item.id,
            media_kind: item.media_kind.as_str().to_string(),
            target_scope: item.target_scope.as_str().to_string(),
            item_hash,
            target_hash,
            target_key: item.target_key.clone(),
            sub_key: item.sub_key.clone(),
            anchor_ms: item.anchor_ms,
            page_index: item.page_index,
            paragraph_index: item.paragraph_index,
            mode: item.mode.as_str().to_string(),
            color: item.color.clone(),
            text: item.text.clone(),
            user_id: item.user_id.0,
            author_name: item.author_name.clone(),
            created_at: item.created_at,
        })
        .exec(&mut db)
        .await
        .map_err(|e| interaction_err("create danmaku", e))?;
        Ok(())
    }

    async fn delete_danmaku(&self, id: Uuid) -> DomainResult<()> {
        let mut db = self.db.clone();
        MediaDanmakuModel::filter_by_id(id)
            .delete()
            .exec(&mut db)
            .await
            .map_err(|e| interaction_err("delete danmaku", e))?;
        Ok(())
    }

    async fn delete_all_by_user(&self, user_id: UserId) -> DomainResult<()> {
        let mut db = self.db.clone();
        // Clean up child replies pointing to any root comments authored by the deleted user
        // so no orphaned reply rows remain.
        let authored = MediaCommentModel::filter_by_user_id(user_id.0)
            .exec(&mut db)
            .await
            .map_err(|e| interaction_err("list user comments for purge", e))?;
        for row in authored {
            if row.parent_id.is_none() {
                MediaCommentModel::filter_by_parent_id(Some(row.id))
                    .delete()
                    .exec(&mut db)
                    .await
                    .map_err(|e| interaction_err("delete replies to purged user", e))?;
            }
        }
        MediaCommentModel::filter_by_user_id(user_id.0)
            .delete()
            .exec(&mut db)
            .await
            .map_err(|e| interaction_err("delete user comments", e))?;
        MediaDanmakuModel::filter_by_user_id(user_id.0)
            .delete()
            .exec(&mut db)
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
        let mut db = self.db.clone();
        let hash = compute_item_hash(media_kind, target_scope, target_key);
        let wanted_kind = media_kind.as_str();
        let wanted_scope = target_scope.as_str();
        let comments = MediaCommentModel::filter_by_item_hash(hash.clone())
            .exec(&mut db)
            .await
            .map_err(|e| interaction_err("list item comments for purge", e))?;
        for c in comments {
            if c.media_kind == wanted_kind
                && c.target_scope == wanted_scope
                && c.target_key == target_key
            {
                MediaCommentModel::filter_by_id(c.id)
                    .delete()
                    .exec(&mut db)
                    .await
                    .map_err(|e| interaction_err("delete item comment", e))?;
            }
        }
        let danmaku = MediaDanmakuModel::filter_by_item_hash(hash)
            .exec(&mut db)
            .await
            .map_err(|e| interaction_err("list item danmaku for purge", e))?;
        for d in danmaku {
            if d.media_kind == wanted_kind
                && d.target_scope == wanted_scope
                && d.target_key == target_key
            {
                MediaDanmakuModel::filter_by_id(d.id)
                    .delete()
                    .exec(&mut db)
                    .await
                    .map_err(|e| interaction_err("delete item danmaku", e))?;
            }
        }
        Ok(())
    }
}
