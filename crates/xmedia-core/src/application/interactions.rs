use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use jiff::Timestamp;

use crate::application::bindings::MediaBindingService;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::error::{DomainError, DomainResult};
use crate::domain::interaction::{
    BatchAnchorCountsQuery, CommentAnchorType, CommentTargetQuery, DanmakuMode, DanmakuTargetQuery,
    InteractionRepository, InteractionTargetRef, InteractionTargetScope, MAX_BATCH_ANCHOR_SUB_KEYS,
    MAX_DANMAKU_ANCHOR_MS, MAX_DANMAKU_PER_TARGET, MediaComment, MediaDanmaku,
    normalize_anchor_value, normalize_hex_color, normalize_sub_key, sanitize_comment_content,
    sanitize_danmaku_text,
};
use crate::domain::user::{User, UserId};

const WRITE_LIMIT_WINDOW: Duration = Duration::from_secs(60);
const COMMENT_WRITES_PER_MINUTE: usize = 30;
const DANMAKU_WRITES_PER_MINUTE: usize = 60;
const RATE_LIMITER_MAX_USERS: usize = 4096;

#[derive(Default)]
struct UserWriteLimiter {
    buckets: Mutex<HashMap<UserId, VecDeque<Instant>>>,
}

impl UserWriteLimiter {
    fn check_and_record(&self, user_id: UserId, max_per_window: usize) -> DomainResult<()> {
        let now = Instant::now();
        let cutoff = now.checked_sub(WRITE_LIMIT_WINDOW).unwrap_or(now);
        let mut map = self.buckets.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() >= RATE_LIMITER_MAX_USERS && !map.contains_key(&user_id) {
            map.retain(|_, q| {
                while q.front().is_some_and(|&t| t < cutoff) {
                    q.pop_front();
                }
                !q.is_empty()
            });
        }
        let q = map.entry(user_id).or_default();
        while q.front().is_some_and(|&t| t < cutoff) {
            q.pop_front();
        }
        if q.len() >= max_per_window {
            return Err(DomainError::TooManyRequests(
                "发送过于频繁，请稍后再试".to_string(),
            ));
        }
        q.push_back(now);
        Ok(())
    }
}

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
pub struct BatchAnchorCountsInput {
    pub media_kind: String,
    #[serde(default)]
    pub target_scope: Option<String>,
    pub target_key: String,
    /// Comma-separated list of sub_keys (e.g. `ch:0,ch:1,ch:2`, max 32).
    pub sub_keys: String,
    #[serde(default)]
    pub anchor_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchAnchorCountsDto {
    pub counts_by_sub_key: HashMap<String, HashMap<String, usize>>,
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
    bindings: Option<Arc<MediaBindingService>>,
    comment_limiter: UserWriteLimiter,
    danmaku_limiter: UserWriteLimiter,
}

impl InteractionService {
    pub fn new(repo: Arc<dyn InteractionRepository>) -> Self {
        Self {
            repo,
            bindings: None,
            comment_limiter: UserWriteLimiter::default(),
            danmaku_limiter: UserWriteLimiter::default(),
        }
    }

    pub fn with_bindings(mut self, bindings: Arc<MediaBindingService>) -> Self {
        self.bindings = Some(bindings);
        self
    }

    async fn check_access(&self, user: &User, target: &InteractionTargetRef) -> DomainResult<()> {
        let Some(ref bindings) = self.bindings else {
            return Ok(());
        };
        if user.role.is_admin() || target.target_scope != InteractionTargetScope::Local {
            return Ok(());
        }
        use crate::domain::library::MediaKind;
        let direct_id = match target.media_kind {
            MediaKind::Book | MediaKind::Comic | MediaKind::Music => {
                Uuid::parse_str(&target.target_key).ok()
            }
            MediaKind::Video => target
                .target_key
                .strip_prefix("show:")
                .and_then(|s| Uuid::parse_str(s).ok()),
        };
        let allowed = if let Some(id) = direct_id {
            bindings.is_bound(user.id, target.media_kind, id).await?
        } else {
            bindings
                .count_bound_items(user.id, target.media_kind)
                .await?
                > 0
        };
        if !allowed {
            return Err(DomainError::Forbidden(
                "无权访问该本地资源的评论与弹幕".into(),
            ));
        }
        Ok(())
    }

    fn display_author(user: &User) -> String {
        let trimmed = user.display_name.trim();
        if trimmed.is_empty() {
            user.username.clone()
        } else {
            trimmed.to_string()
        }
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
        let target = InteractionTargetRef::parse(
            &query.media_kind,
            query.target_scope.as_deref(),
            &query.target_key,
            query.sub_key.as_deref(),
        )?;
        self.check_access(viewer, &target).await?;

        let sub_key_opt = query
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
                media_kind: target.media_kind,
                target_scope: target.target_scope,
                target_key: target.target_key,
                sub_key: sub_key_opt,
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

        let mut roots: Vec<MediaComment> = Vec::new();
        let mut children_by_parent: HashMap<Uuid, Vec<MediaComment>> = HashMap::new();
        for row in rows {
            if let Some(pid) = row.parent_id {
                children_by_parent.entry(pid).or_default().push(row);
            } else {
                roots.push(row);
            }
        }

        // Count only reachable replies attached to an existing root to keep counts strictly consistent.
        let total_with_replies: usize = roots
            .iter()
            .map(|r| 1 + children_by_parent.get(&r.id).map_or(0, Vec::len))
            .sum();

        let oldest_first = matches!(query.sort.as_deref().map(str::trim), Some("oldest" | "asc"));
        roots.sort_by(|a, b| {
            if oldest_first {
                a.created_at
                    .cmp(&b.created_at)
                    .then_with(|| a.id.cmp(&b.id))
            } else {
                b.created_at
                    .cmp(&a.created_at)
                    .then_with(|| b.id.cmp(&a.id))
            }
        });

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

    pub async fn batch_anchor_counts(
        &self,
        viewer: &User,
        input: BatchAnchorCountsInput,
    ) -> DomainResult<BatchAnchorCountsDto> {
        let target = InteractionTargetRef::parse(
            &input.media_kind,
            input.target_scope.as_deref(),
            &input.target_key,
            None,
        )?;
        self.check_access(viewer, &target).await?;

        let anchor_type = input
            .anchor_type
            .as_deref()
            .map(CommentAnchorType::parse)
            .transpose()?
            .unwrap_or(CommentAnchorType::Paragraph);
        if anchor_type == CommentAnchorType::None {
            return Ok(BatchAnchorCountsDto {
                counts_by_sub_key: HashMap::new(),
            });
        }

        let mut sub_keys = Vec::new();
        for raw in input.sub_keys.split(',') {
            let norm = normalize_sub_key(Some(raw))?;
            if !norm.is_empty() && !sub_keys.contains(&norm) {
                sub_keys.push(norm);
                if sub_keys.len() >= MAX_BATCH_ANCHOR_SUB_KEYS {
                    break;
                }
            }
        }
        if sub_keys.is_empty() {
            return Ok(BatchAnchorCountsDto {
                counts_by_sub_key: HashMap::new(),
            });
        }

        let counts_by_sub_key = self
            .repo
            .batch_anchor_counts(&BatchAnchorCountsQuery {
                media_kind: target.media_kind,
                target_scope: target.target_scope,
                target_key: target.target_key,
                sub_keys,
                anchor_type,
            })
            .await?;

        Ok(BatchAnchorCountsDto { counts_by_sub_key })
    }

    pub async fn create_comment(
        &self,
        user: &User,
        input: CreateLocalCommentInput,
    ) -> DomainResult<LocalCommentDto> {
        self.comment_limiter
            .check_and_record(user.id, COMMENT_WRITES_PER_MINUTE)?;
        let target = InteractionTargetRef::parse(
            &input.media_kind,
            input.target_scope.as_deref(),
            &input.target_key,
            input.sub_key.as_deref(),
        )?;
        self.check_access(user, &target).await?;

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
            if parent.media_kind != target.media_kind
                || parent.target_scope != target.target_scope
                || parent.target_key != target.target_key
                || parent.sub_key != target.sub_key
            {
                return Err(DomainError::Validation(
                    "parent comment does not belong to this media target".into(),
                ));
            }
            // Always flatten replies into 2 levels and unconditionally inherit parent's anchor
            // so child replies can never become orphaned across anchor filters.
            effective_parent_id = Some(parent.parent_id.unwrap_or(parent.id));
            if reply_to_user_name.is_none() && parent.parent_id.is_some() {
                reply_to_user_name = Some(parent.author_name.clone());
            }
            anchor_type = parent.anchor_type;
            anchor_value = parent.anchor_value;
        }

        let now = Timestamp::now();
        let comment = MediaComment {
            id: Uuid::now_v7(),
            media_kind: target.media_kind,
            target_scope: target.target_scope,
            target_key: target.target_key,
            sub_key: target.sub_key,
            anchor_type,
            anchor_value,
            parent_id: effective_parent_id,
            reply_to_user_name,
            user_id: user.id,
            author_name: Self::display_author(user),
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
                "only the author or an administrator can delete this comment".into(),
            ));
        }
        self.repo.delete_comment_and_replies(id).await
    }

    pub async fn list_danmaku(
        &self,
        viewer: &User,
        query: ListLocalDanmakuQuery,
    ) -> DomainResult<LocalDanmakuListDto> {
        let target = InteractionTargetRef::parse(
            &query.media_kind,
            query.target_scope.as_deref(),
            &query.target_key,
            query.sub_key.as_deref(),
        )?;
        self.check_access(viewer, &target).await?;

        let mut rows = self
            .repo
            .list_danmaku(&DanmakuTargetQuery {
                media_kind: target.media_kind,
                target_scope: target.target_scope,
                target_key: target.target_key,
                sub_key: target.sub_key,
                page_index: query.page_index,
            })
            .await?;

        rows.sort_by(|a, b| {
            a.anchor_ms
                .cmp(&b.anchor_ms)
                .then_with(|| a.created_at.cmp(&b.created_at))
                .then_with(|| a.id.cmp(&b.id))
        });
        if rows.len() > MAX_DANMAKU_PER_TARGET {
            rows.truncate(MAX_DANMAKU_PER_TARGET);
        }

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
        self.danmaku_limiter
            .check_and_record(user.id, DANMAKU_WRITES_PER_MINUTE)?;
        let target = InteractionTargetRef::parse(
            &input.media_kind,
            input.target_scope.as_deref(),
            &input.target_key,
            input.sub_key.as_deref(),
        )?;
        self.check_access(user, &target).await?;

        let existing_count = self
            .repo
            .count_danmaku(&DanmakuTargetQuery {
                media_kind: target.media_kind,
                target_scope: target.target_scope,
                target_key: target.target_key.clone(),
                sub_key: target.sub_key.clone(),
                page_index: None,
            })
            .await?;
        if existing_count >= MAX_DANMAKU_PER_TARGET {
            return Err(DomainError::Validation(format!(
                "当前内容弹幕数量已达上限（{MAX_DANMAKU_PER_TARGET} 条）"
            )));
        }

        let mode = input
            .mode
            .as_deref()
            .map(DanmakuMode::parse)
            .transpose()?
            .unwrap_or_default();
        let color = normalize_hex_color(input.color.as_deref());
        let text = sanitize_danmaku_text(&input.text)?;
        let anchor_ms = input.anchor_ms.unwrap_or(0).clamp(0, MAX_DANMAKU_ANCHOR_MS);
        let page_index = input.page_index.map(|p| p.clamp(0, 100_000));
        let paragraph_index = input.paragraph_index.map(|p| p.clamp(0, 1_000_000));

        let item = MediaDanmaku {
            id: Uuid::now_v7(),
            media_kind: target.media_kind,
            target_scope: target.target_scope,
            target_key: target.target_key,
            sub_key: target.sub_key,
            anchor_ms,
            page_index,
            paragraph_index,
            mode,
            color,
            text,
            user_id: user.id,
            author_name: Self::display_author(user),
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
                "only the author or an administrator can delete this danmaku".into(),
            ));
        }
        self.repo.delete_danmaku(id).await
    }

    pub async fn purge_item(
        &self,
        media_kind: crate::domain::library::MediaKind,
        target_scope: InteractionTargetScope,
        target_key: &str,
    ) -> DomainResult<()> {
        self.repo
            .delete_all_by_item(media_kind, target_scope, target_key)
            .await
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
    async fn comments_replies_anchor_counts_rbac_batch_and_danmaku_roundtrip() {
        let dir = TempDir::new().unwrap();
        let db_url = format!("sqlite:{}", dir.path().join("interactions.db").display());
        let mut set = ModelSet::new();
        register_core_models(&mut set);
        let mut db = Db::builder().models(set).connect(&db_url).await.unwrap();
        ensure_core_schema(&mut db, &db_url).await.unwrap();

        let repo = Arc::new(ToastyInteractionRepository::new(db));
        let svc = InteractionService::new(repo.clone());

        let alice = make_user("Alice", UserRole::Member);
        let bob = make_user("Bob", UserRole::Member);
        let admin = make_user("Admin", UserRole::Admin);

        // 1. Root comment + reply with mismatched anchor_value (must be overridden to parent anchor!)
        let root = svc
            .create_comment(
                &alice,
                CreateLocalCommentInput {
                    media_kind: "book".into(),
                    target_scope: Some("online".into()),
                    target_key: "src1::book1".into(),
                    sub_key: Some("ch:0".into()),
                    anchor_type: Some("paragraph".into()),
                    anchor_value: Some("3|a1b2c3d4".into()),
                    parent_id: None,
                    reply_to_user_name: None,
                    content: "  第一条段评  ".into(),
                },
            )
            .await
            .unwrap();
        assert_eq!(root.content, "第一条段评");

        let reply = svc
            .create_comment(
                &bob,
                CreateLocalCommentInput {
                    media_kind: "book".into(),
                    target_scope: Some("online".into()),
                    target_key: "src1::book1".into(),
                    sub_key: Some("ch:0".into()),
                    // Deliberately try to spoof a mismatched anchor: must inherit parent's!
                    anchor_type: Some("page".into()),
                    anchor_value: Some("999".into()),
                    parent_id: Some(root.id),
                    reply_to_user_name: None,
                    content: "回复 Alice".into(),
                },
            )
            .await
            .unwrap();
        assert_eq!(reply.parent_id, Some(root.id));
        assert_eq!(reply.anchor_type, "paragraph");
        assert_eq!(reply.anchor_value, "3|a1b2c3d4");

        let nested = svc
            .create_comment(
                &alice,
                CreateLocalCommentInput {
                    media_kind: "book".into(),
                    target_scope: Some("online".into()),
                    target_key: "src1::book1".into(),
                    sub_key: Some("ch:0".into()),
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

        // 2. Batch anchor counts across multiple chapters in a single query
        let batch = svc
            .batch_anchor_counts(
                &bob,
                BatchAnchorCountsInput {
                    media_kind: "book".into(),
                    target_scope: Some("online".into()),
                    target_key: "src1::book1".into(),
                    sub_keys: "ch:0,ch:1,ch:0".into(),
                    anchor_type: Some("paragraph".into()),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            batch
                .counts_by_sub_key
                .get("ch:0")
                .and_then(|m| m.get("3|a1b2c3d4")),
            Some(&3)
        );
        assert!(!batch.counts_by_sub_key.contains_key("ch:1"));

        // 3. Purging Alice cascades replies to Alice's root comment (zero orphans left for Bob)
        repo.delete_all_by_user(alice.id).await.unwrap();
        let after_purge = svc
            .list_comments(
                &admin,
                ListLocalCommentsQuery {
                    media_kind: "book".into(),
                    target_scope: Some("online".into()),
                    target_key: "src1::book1".into(),
                    sub_key: Some("ch:0".into()),
                    anchor_type: None,
                    anchor_value: None,
                    sort: None,
                    page: Some(1),
                    page_size: Some(20),
                },
            )
            .await
            .unwrap();
        assert_eq!(after_purge.total, 0);
        assert_eq!(after_purge.total_with_replies, 0);

        // 4. Danmaku CRUD + sorting + RBAC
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

    #[tokio::test]
    async fn local_binding_auth_rate_limit_and_binding_purge_cleanup() {
        use crate::domain::library::MediaKind;
        use crate::domain::repository::BindingDeleteScope;
        use crate::infra::persistence::repositories::ToastyUserMediaBindingRepository;

        let dir = TempDir::new().unwrap();
        let db_url = format!(
            "sqlite:{}",
            dir.path().join("interactions_sec.db").display()
        );
        let mut set = ModelSet::new();
        register_core_models(&mut set);
        let mut db = Db::builder().models(set).connect(&db_url).await.unwrap();
        ensure_core_schema(&mut db, &db_url).await.unwrap();

        let repo = Arc::new(ToastyInteractionRepository::new(db.clone()));
        let binding_repo = Arc::new(ToastyUserMediaBindingRepository::new(db));
        let bindings = Arc::new(
            MediaBindingService::new(binding_repo, None).with_interactions_cleanup(repo.clone()),
        );
        let svc = InteractionService::new(repo.clone()).with_bindings(bindings.clone());

        let alice = make_user("Alice", UserRole::Member);
        let admin = make_user("Admin", UserRole::Admin);
        let book_id = Uuid::now_v7();

        // Unbound member cannot read or write local target
        let denied = svc
            .list_comments(
                &alice,
                ListLocalCommentsQuery {
                    media_kind: "book".into(),
                    target_scope: Some("local".into()),
                    target_key: book_id.to_string(),
                    sub_key: None,
                    anchor_type: None,
                    anchor_value: None,
                    sort: None,
                    page: Some(1),
                    page_size: Some(20),
                },
            )
            .await;
        assert!(matches!(denied, Err(DomainError::Forbidden(_))));

        // Bind book to Alice -> allowed to post comment & danmaku
        bindings
            .bind(alice.id, MediaKind::Book, book_id)
            .await
            .unwrap();
        svc.create_comment(
            &alice,
            CreateLocalCommentInput {
                media_kind: "book".into(),
                target_scope: Some("local".into()),
                target_key: book_id.to_string(),
                sub_key: Some("ch:0".into()),
                anchor_type: None,
                anchor_value: None,
                parent_id: None,
                reply_to_user_name: None,
                content: "Local comment".into(),
            },
        )
        .await
        .unwrap();

        // Purging the item binding automatically cleans up local interactions
        bindings
            .purge(BindingDeleteScope::Item {
                media_kind: MediaKind::Book,
                item_id: book_id,
            })
            .await
            .unwrap();
        let after = svc
            .list_comments(
                &admin,
                ListLocalCommentsQuery {
                    media_kind: "book".into(),
                    target_scope: Some("local".into()),
                    target_key: book_id.to_string(),
                    sub_key: Some("ch:0".into()),
                    anchor_type: None,
                    anchor_value: None,
                    sort: None,
                    page: Some(1),
                    page_size: Some(20),
                },
            )
            .await
            .unwrap();
        assert_eq!(after.total, 0);

        // Rate limiter enforces per-minute cap
        let limiter = UserWriteLimiter::default();
        for _ in 0..3 {
            limiter.check_and_record(alice.id, 3).unwrap();
        }
        assert!(matches!(
            limiter.check_and_record(alice.id, 3),
            Err(DomainError::TooManyRequests(_))
        ));
    }
}
