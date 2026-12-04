use std::collections::HashMap;
use std::sync::Arc;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::error::{DomainError, DomainResult};
use crate::domain::interaction::{
    CommentAnchorType, CommentTargetQuery, DanmakuMode, DanmakuTargetQuery, InteractionRepository,
    InteractionTargetScope, MAX_DANMAKU_ANCHOR_MS, MediaComment, MediaDanmaku,
    normalize_anchor_value, normalize_hex_color, normalize_sub_key, normalize_target_key,
    sanitize_comment_content, sanitize_danmaku_text,
};
use crate::domain::library::MediaKind;
use crate::domain::user::User;

#[derive(Debug, Clone, Deserialize)]
pub struct ListLocalCommentsQuery {
    pub media_kind: String,
    #[serde(default)]
    pub target_scope: Option<String>,
    pub target_key: String,
    #[serde(default)]
    pub sub_key: Option<String>,
    #[serde(default)]
    pub anchor_type: Option<String>,
    #[serde(default)]
    pub anchor_value: Option<String>,
    #[serde(default)]
    pub sort: Option<String>,
    #[serde(default)]
    pub page: Option<u32>,
    #[serde(default)]
    pub page_size: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateLocalCommentInput {
    pub media_kind: String,
    #[serde(default)]
    pub target_scope: Option<String>,
    pub target_key: String,
    #[serde(default)]
    pub sub_key: Option<String>,
    #[serde(default)]
    pub anchor_type: Option<String>,
    #[serde(default)]
    pub anchor_value: Option<String>,
    #[serde(default)]
    pub parent_id: Option<Uuid>,
    #[serde(default)]
    pub reply_to_user_name: Option<String>,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalCommentDto {
    pub id: Uuid,
    pub source: String,
    pub media_kind: String,
    pub target_scope: String,
    pub target_key: String,
    pub sub_key: String,
    pub anchor_type: String,
    pub anchor_value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to_user_name: Option<String>,
    pub user_id: Uuid,
    pub author_name: String,
    pub content: String,
    pub created_at: String,
    pub can_delete: bool,
    pub reply_count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replies: Vec<LocalCommentDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalCommentsPageDto {
    pub items: Vec<LocalCommentDto>,
    pub total: usize,
    pub total_with_replies: usize,
    pub page: u32,
    pub page_size: u32,
    pub has_more: bool,
    /// Optional count map by anchor_value (e.g. paragraph index -> comment count) when queried
    /// with `anchor_type` and no specific `anchor_value`.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub anchor_counts: HashMap<String, usize>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ListLocalDanmakuQuery {
    pub media_kind: String,
    #[serde(default)]
    pub target_scope: Option<String>,
    pub target_key: String,
    #[serde(default)]
    pub sub_key: Option<String>,
    #[serde(default)]
    pub page_index: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateLocalDanmakuInput {
    pub media_kind: String,
    #[serde(default)]
    pub target_scope: Option<String>,
    pub target_key: String,
    #[serde(default)]
    pub sub_key: Option<String>,
    #[serde(default)]
    pub anchor_ms: Option<i64>,
    #[serde(default)]
    pub page_index: Option<i64>,
    #[serde(default)]
    pub paragraph_index: Option<i64>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalDanmakuDto {
    pub id: String,
    pub source: String,
    pub anchor_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_index: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paragraph_index: Option<i64>,
    pub mode: String,
    pub color: String,
    pub text: String,
    pub user_id: Uuid,
    pub author_name: String,
    pub created_at: String,
    pub can_delete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalDanmakuListDto {
    pub items: Vec<LocalDanmakuDto>,
    pub total: usize,
}

pub struct InteractionService {
    repo: Arc<dyn InteractionRepository>,
}

impl InteractionService {
    pub fn new(repo: Arc<dyn InteractionRepository>) -> Self {
        Self { repo }
    }

    fn comment_dto(
        c: MediaComment,
        viewer: &User,
        replies: Vec<LocalCommentDto>,
    ) -> LocalCommentDto {
        let can_delete = c.user_id == viewer.id || viewer.role.is_admin();
        let reply_count = replies.len();
        LocalCommentDto {
            id: c.id,
            source: "local".to_string(),
            media_kind: c.media_kind.as_str().to_string(),
            target_scope: c.target_scope.as_str().to_string(),
            target_key: c.target_key,
            sub_key: c.sub_key,
            anchor_type: c.anchor_type.as_str().to_string(),
            anchor_value: c.anchor_value,
            parent_id: c.parent_id,
            reply_to_user_name: c.reply_to_user_name,
            user_id: c.user_id.0,
            author_name: c.author_name,
            content: c.content,
            created_at: c.created_at.to_string(),
            can_delete,
            reply_count,
            replies,
        }
    }

    fn danmaku_dto(d: MediaDanmaku, viewer: &User) -> LocalDanmakuDto {
        let can_delete = d.user_id == viewer.id || viewer.role.is_admin();
        LocalDanmakuDto {
            id: d.id.to_string(),
            source: "local".to_string(),
            anchor_ms: d.anchor_ms,
            page_index: d.page_index,
            paragraph_index: d.paragraph_index,
            mode: d.mode.as_str().to_string(),
            color: d.color,
            text: d.text,
            user_id: d.user_id.0,
            author_name: d.author_name,
            created_at: d.created_at.to_string(),
            can_delete,
        }
    }

    pub async fn list_comments(
        &self,
        viewer: &User,
        query: ListLocalCommentsQuery,
    ) -> DomainResult<LocalCommentsPageDto> {
        let media_kind = MediaKind::parse(&query.media_kind)?;
        let target_scope = query
            .target_scope
            .as_deref()
            .map(InteractionTargetScope::parse)
            .transpose()?
            .unwrap_or_default();
        let target_key = normalize_target_key(&query.target_key)?;
        let sub_key = query
            .sub_key
            .as_deref()
            .map(|s| normalize_sub_key(Some(s)))
            .transpose()?;
        let filter_anchor_type = query
            .anchor_type
            .as_deref()
            .map(CommentAnchorType::parse)
            .transpose()?;
        let filter_anchor_value = query
            .anchor_value
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let mut rows = self
            .repo
            .list_comments(&CommentTargetQuery {
                media_kind,
                target_scope,
                target_key,
                sub_key,
            })
            .await?;

        let mut anchor_counts: HashMap<String, usize> = HashMap::new();
        if let Some(at) = filter_anchor_type {
            if filter_anchor_value.is_none() && at != CommentAnchorType::None {
                for row in &rows {
                    if row.anchor_type == at && !row.anchor_value.is_empty() {
                        *anchor_counts.entry(row.anchor_value.clone()).or_insert(0) += 1;
                    }
                }
            }
            rows.retain(|r| {
                r.anchor_type == at && filter_anchor_value.is_none_or(|val| r.anchor_value == val)
            });
        } else if let Some(val) = filter_anchor_value {
            rows.retain(|r| r.anchor_value == val);
        }

        let total_with_replies = rows.len();

        let mut roots: Vec<MediaComment> = Vec::new();
        let mut children_by_parent: HashMap<Uuid, Vec<MediaComment>> = HashMap::new();
        for row in rows {
            if let Some(pid) = row.parent_id {
                children_by_parent.entry(pid).or_default().push(row);
            } else {
                roots.push(row);
            }
        }

        let oldest_first = matches!(query.sort.as_deref().map(str::trim), Some("oldest" | "asc"));
        if oldest_first {
            roots.sort_by(|a, b| {
                a.created_at
                    .cmp(&b.created_at)
                    .then_with(|| a.id.cmp(&b.id))
            });
        } else {
            roots.sort_by(|a, b| {
                b.created_at
                    .cmp(&a.created_at)
                    .then_with(|| b.id.cmp(&a.id))
            });
        }

        let total = roots.len();
        let page = query.page.unwrap_or(1).max(1);
        let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
        let start = ((page - 1) as usize).saturating_mul(page_size as usize);
        let end = start.saturating_add(page_size as usize).min(total);
        let has_more = end < total;

        let items = if start < total {
            roots[start..end]
                .iter()
                .cloned()
                .map(|root| {
                    let mut child_rows = children_by_parent.remove(&root.id).unwrap_or_default();
                    child_rows.sort_by(|a, b| {
                        a.created_at
                            .cmp(&b.created_at)
                            .then_with(|| a.id.cmp(&b.id))
                    });
                    let replies = child_rows
                        .into_iter()
                        .map(|ch| Self::comment_dto(ch, viewer, Vec::new()))
                        .collect();
                    Self::comment_dto(root, viewer, replies)
                })
                .collect()
        } else {
            Vec::new()
        };

        Ok(LocalCommentsPageDto {
            items,
            total,
            total_with_replies,
            page,
            page_size,
            has_more,
            anchor_counts,
        })
    }

    pub async fn create_comment(
        &self,
        user: &User,
        input: CreateLocalCommentInput,
    ) -> DomainResult<LocalCommentDto> {
        let media_kind = MediaKind::parse(&input.media_kind)?;
        let target_scope = input
            .target_scope
            .as_deref()
            .map(InteractionTargetScope::parse)
            .transpose()?
            .unwrap_or_default();
        let target_key = normalize_target_key(&input.target_key)?;
        let sub_key = normalize_sub_key(input.sub_key.as_deref())?;
        let mut anchor_type = input
            .anchor_type
            .as_deref()
            .map(CommentAnchorType::parse)
            .transpose()?
            .unwrap_or_default();
        let mut anchor_value = normalize_anchor_value(anchor_type, input.anchor_value.as_deref())?;
        let content = sanitize_comment_content(&input.content)?;

        let mut effective_parent_id = None;
        let mut reply_to_user_name = input
            .reply_to_user_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(64).collect::<String>());

        if let Some(pid) = input.parent_id {
            let parent = self
                .repo
                .find_comment_by_id(pid)
                .await?
                .ok_or_else(|| DomainError::NotFound("parent comment not found".into()))?;
            if parent.media_kind != media_kind
                || parent.target_scope != target_scope
                || parent.target_key != target_key
                || parent.sub_key != sub_key
            {
                return Err(DomainError::Validation(
                    "parent comment does not belong to this media target".into(),
                ));
            }
            // Flatten replies into a clean 2-level thread while retaining who was replied to.
            effective_parent_id = Some(parent.parent_id.unwrap_or(parent.id));
            if reply_to_user_name.is_none() && parent.parent_id.is_some() {
                reply_to_user_name = Some(parent.author_name.clone());
            }
            // Inherit anchor from parent comment if not explicitly overridden.
            if anchor_type == CommentAnchorType::None
                && parent.anchor_type != CommentAnchorType::None
            {
                anchor_type = parent.anchor_type;
                anchor_value = parent.anchor_value;
            }
        }

        let author_name = if !user.display_name.trim().is_empty() {
            user.display_name.trim().to_string()
        } else {
            user.username.clone()
        };
        let now = Timestamp::now();
        let comment = MediaComment {
            id: Uuid::now_v7(),
            media_kind,
            target_scope,
            target_key,
            sub_key,
            anchor_type,
            anchor_value,
            parent_id: effective_parent_id,
            reply_to_user_name,
            user_id: user.id,
            author_name,
            content,
            created_at: now,
            updated_at: now,
        };
        self.repo.create_comment(&comment).await?;
        Ok(Self::comment_dto(comment, user, Vec::new()))
    }

    pub async fn delete_comment(&self, user: &User, id: Uuid) -> DomainResult<()> {
        let existing = self
            .repo
            .find_comment_by_id(id)
            .await?
            .ok_or_else(|| DomainError::NotFound("comment not found".into()))?;
        if existing.user_id != user.id && !user.role.is_admin() {
            return Err(DomainError::Forbidden(
                "you can only delete your own comments".into(),
            ));
        }
        self.repo.delete_comment_and_replies(id).await
    }

    pub async fn list_danmaku(
        &self,
        viewer: &User,
        query: ListLocalDanmakuQuery,
    ) -> DomainResult<LocalDanmakuListDto> {
        let media_kind = MediaKind::parse(&query.media_kind)?;
        let target_scope = query
            .target_scope
            .as_deref()
            .map(InteractionTargetScope::parse)
            .transpose()?
            .unwrap_or_default();
        let target_key = normalize_target_key(&query.target_key)?;
        let sub_key = normalize_sub_key(query.sub_key.as_deref())?;

        let mut rows = self
            .repo
            .list_danmaku(&DanmakuTargetQuery {
                media_kind,
                target_scope,
                target_key,
                sub_key,
                page_index: query.page_index,
            })
            .await?;
        rows.sort_by(|a, b| {
            a.anchor_ms
                .cmp(&b.anchor_ms)
                .then_with(|| a.created_at.cmp(&b.created_at))
        });
        let total = rows.len();
        let items = rows
            .into_iter()
            .map(|d| Self::danmaku_dto(d, viewer))
            .collect();
        Ok(LocalDanmakuListDto { items, total })
    }

    pub async fn create_danmaku(
        &self,
        user: &User,
        input: CreateLocalDanmakuInput,
    ) -> DomainResult<LocalDanmakuDto> {
        let media_kind = MediaKind::parse(&input.media_kind)?;
        let target_scope = input
            .target_scope
            .as_deref()
            .map(InteractionTargetScope::parse)
            .transpose()?
            .unwrap_or_default();
        let target_key = normalize_target_key(&input.target_key)?;
        let sub_key = normalize_sub_key(input.sub_key.as_deref())?;
        let anchor_ms = input.anchor_ms.unwrap_or(0).clamp(0, MAX_DANMAKU_ANCHOR_MS);
        let page_index = input.page_index.filter(|&p| p >= 0);
        let paragraph_index = input.paragraph_index.filter(|&p| p >= 0);
        let mode = input
            .mode
            .as_deref()
            .map(DanmakuMode::parse)
            .transpose()?
            .unwrap_or_default();
        let color = normalize_hex_color(input.color.as_deref());
        let text = sanitize_danmaku_text(&input.text)?;

        let author_name = if !user.display_name.trim().is_empty() {
            user.display_name.trim().to_string()
        } else {
            user.username.clone()
        };
        let item = MediaDanmaku {
            id: Uuid::now_v7(),
            media_kind,
            target_scope,
            target_key,
            sub_key,
            anchor_ms,
            page_index,
            paragraph_index,
            mode,
            color,
            text,
            user_id: user.id,
            author_name,
            created_at: Timestamp::now(),
        };
        self.repo.create_danmaku(&item).await?;
        Ok(Self::danmaku_dto(item, user))
    }

    pub async fn delete_danmaku(&self, user: &User, id: Uuid) -> DomainResult<()> {
        let existing = self
            .repo
            .find_danmaku_by_id(id)
            .await?
            .ok_or_else(|| DomainError::NotFound("danmaku not found".into()))?;
        if existing.user_id != user.id && !user.role.is_admin() {
            return Err(DomainError::Forbidden(
                "you can only delete your own danmaku".into(),
            ));
        }
        self.repo.delete_danmaku(id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::user::{UserId, UserPreferences, UserRole};
    use crate::infra::persistence::repositories::ToastyInteractionRepository;
    use crate::infra::persistence::{ensure_core_schema, register_core_models};
    use tempfile::TempDir;
    use toasty::Db;
    use toasty::schema::ModelSet;

    fn make_user(name: &str, role: UserRole) -> User {
        let now = Timestamp::now();
        User {
            id: UserId::new(),
            username: name.to_string(),
            display_name: name.to_string(),
            password_hash: String::new(),
            subsonic_secret_enc: String::new(),
            api_key: String::new(),
            role,
            is_active: true,
            preferences: UserPreferences::default(),
            created_at: now,
            updated_at: now,
        }
    }

    #[tokio::test]
    async fn comments_replies_anchor_counts_rbac_and_danmaku_roundtrip() {
        let dir = TempDir::new().unwrap();
        let db_url = format!("sqlite:{}", dir.path().join("interactions.db").display());
        let mut set = ModelSet::new();
        register_core_models(&mut set);
        let mut db = Db::builder().models(set).connect(&db_url).await.unwrap();
        ensure_core_schema(&mut db, &db_url).await.unwrap();

        let repo = Arc::new(ToastyInteractionRepository::new(db));
        let svc = InteractionService::new(repo);

        let alice = make_user("Alice", UserRole::Member);
        let bob = make_user("Bob", UserRole::Member);
        let admin = make_user("Admin", UserRole::Admin);

        // 1. Create root comment and threaded reply + nested reply flattening
        let root = svc
            .create_comment(
                &alice,
                CreateLocalCommentInput {
                    media_kind: "video".into(),
                    target_scope: Some("online".into()),
                    target_key: "src1::BV123".into(),
                    sub_key: Some("ep1".into()),
                    anchor_type: Some("paragraph".into()),
                    anchor_value: Some("3".into()),
                    parent_id: None,
                    reply_to_user_name: None,
                    content: "  第一条评论  ".into(),
                },
            )
            .await
            .unwrap();
        assert_eq!(root.content, "第一条评论");

        let reply = svc
            .create_comment(
                &bob,
                CreateLocalCommentInput {
                    media_kind: "video".into(),
                    target_scope: Some("online".into()),
                    target_key: "src1::BV123".into(),
                    sub_key: Some("ep1".into()),
                    anchor_type: None,
                    anchor_value: None,
                    parent_id: Some(root.id),
                    reply_to_user_name: None,
                    content: "回复 Alice".into(),
                },
            )
            .await
            .unwrap();
        assert_eq!(reply.parent_id, Some(root.id));
        assert_eq!(reply.anchor_type, "paragraph");
        assert_eq!(reply.anchor_value, "3");

        let nested = svc
            .create_comment(
                &alice,
                CreateLocalCommentInput {
                    media_kind: "video".into(),
                    target_scope: Some("online".into()),
                    target_key: "src1::BV123".into(),
                    sub_key: Some("ep1".into()),
                    anchor_type: None,
                    anchor_value: None,
                    parent_id: Some(reply.id),
                    reply_to_user_name: None,
                    content: "楼中楼回复 Bob".into(),
                },
            )
            .await
            .unwrap();
        assert_eq!(nested.parent_id, Some(root.id));
        assert_eq!(nested.reply_to_user_name.as_deref(), Some("Bob"));

        let page = svc
            .list_comments(
                &bob,
                ListLocalCommentsQuery {
                    media_kind: "video".into(),
                    target_scope: Some("online".into()),
                    target_key: "src1::BV123".into(),
                    sub_key: Some("ep1".into()),
                    anchor_type: Some("paragraph".into()),
                    anchor_value: None,
                    sort: None,
                    page: Some(1),
                    page_size: Some(20),
                },
            )
            .await
            .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.total_with_replies, 3);
        assert_eq!(page.anchor_counts.get("3"), Some(&3));
        assert!(!page.items[0].can_delete); // Bob cannot delete Alice's root
        assert_eq!(page.items[0].replies.len(), 2);
        assert!(page.items[0].replies[0].can_delete); // Bob can delete his own reply

        // 2. RBAC enforcement on delete
        let forbidden = svc.delete_comment(&bob, root.id).await;
        assert!(matches!(forbidden, Err(DomainError::Forbidden(_))));
        svc.delete_comment(&admin, root.id).await.unwrap();

        let after_del = svc
            .list_comments(
                &admin,
                ListLocalCommentsQuery {
                    media_kind: "video".into(),
                    target_scope: Some("online".into()),
                    target_key: "src1::BV123".into(),
                    sub_key: Some("ep1".into()),
                    anchor_type: None,
                    anchor_value: None,
                    sort: None,
                    page: Some(1),
                    page_size: Some(20),
                },
            )
            .await
            .unwrap();
        assert_eq!(after_del.total, 0);
        assert_eq!(after_del.total_with_replies, 0);

        // 3. Danmaku CRUD + sorting + RBAC
        let dm2 = svc
            .create_danmaku(
                &alice,
                CreateLocalDanmakuInput {
                    media_kind: "music".into(),
                    target_scope: Some("local".into()),
                    target_key: "track-1".into(),
                    sub_key: None,
                    anchor_ms: Some(12_000),
                    page_index: None,
                    paragraph_index: None,
                    mode: Some("top".into()),
                    color: Some("#0f0".into()),
                    text: "高潮来了\n太好听".into(),
                },
            )
            .await
            .unwrap();
        assert_eq!(dm2.color, "#00FF00");
        assert_eq!(dm2.text, "高潮来了 太好听");

        let dm1 = svc
            .create_danmaku(
                &bob,
                CreateLocalDanmakuInput {
                    media_kind: "music".into(),
                    target_scope: Some("local".into()),
                    target_key: "track-1".into(),
                    sub_key: None,
                    anchor_ms: Some(3_000),
                    page_index: None,
                    paragraph_index: None,
                    mode: None,
                    color: None,
                    text: "前奏绝了".into(),
                },
            )
            .await
            .unwrap();

        let list = svc
            .list_danmaku(
                &alice,
                ListLocalDanmakuQuery {
                    media_kind: "music".into(),
                    target_scope: Some("local".into()),
                    target_key: "track-1".into(),
                    sub_key: None,
                    page_index: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(list.total, 2);
        assert_eq!(list.items[0].anchor_ms, 3_000);
        assert_eq!(list.items[1].anchor_ms, 12_000);

        let forbidden_dm = svc
            .delete_danmaku(&alice, Uuid::parse_str(&dm1.id).unwrap())
            .await;
        assert!(matches!(forbidden_dm, Err(DomainError::Forbidden(_))));
        svc.delete_danmaku(&bob, Uuid::parse_str(&dm1.id).unwrap())
            .await
            .unwrap();
    }
}
