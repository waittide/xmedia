//! Universal local comment and danmaku domain types shared across all four media domains
//! (`book`, `comic`, `music`, `video`) for both local library items and online/remote targets.

use async_trait::async_trait;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use xmedia_formats::common::sha256_hex;

use crate::domain::error::{DomainError, DomainResult};
use crate::domain::library::MediaKind;
use crate::domain::user::UserId;

pub const MAX_TARGET_KEY_CHARS: usize = 1024;
pub const MAX_SUB_KEY_CHARS: usize = 512;
pub const MAX_ANCHOR_VALUE_CHARS: usize = 128;
pub const MAX_COMMENT_CONTENT_CHARS: usize = 2000;
pub const MAX_DANMAKU_TEXT_CHARS: usize = 160;
pub const MAX_DANMAKU_ANCHOR_MS: i64 = 86_400_000; // 24 hours
pub const MAX_DANMAKU_PER_TARGET: usize = 5_000;
pub const MAX_BATCH_ANCHOR_SUB_KEYS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum InteractionTargetScope {
    #[default]
    Local,
    Online,
    Remote,
}

impl InteractionTargetScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Online => "online",
            Self::Remote => "remote",
        }
    }

    pub fn parse(raw: &str) -> DomainResult<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "local" => Ok(Self::Local),
            "online" => Ok(Self::Online),
            "remote" => Ok(Self::Remote),
            other => Err(DomainError::Validation(format!(
                "invalid interaction target_scope: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CommentAnchorType {
    #[default]
    None,
    TimeMs,
    Page,
    Paragraph,
}

impl CommentAnchorType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::TimeMs => "time_ms",
            Self::Page => "page",
            Self::Paragraph => "paragraph",
        }
    }

    pub fn parse(raw: &str) -> DomainResult<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "none" => Ok(Self::None),
            "time_ms" => Ok(Self::TimeMs),
            "page" => Ok(Self::Page),
            "paragraph" => Ok(Self::Paragraph),
            other => Err(DomainError::Validation(format!(
                "invalid comment anchor_type: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DanmakuMode {
    #[default]
    Scroll,
    Top,
    Bottom,
}

impl DanmakuMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scroll => "scroll",
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }

    pub fn parse(raw: &str) -> DomainResult<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "scroll" | "rtl" => Ok(Self::Scroll),
            "top" => Ok(Self::Top),
            "bottom" => Ok(Self::Bottom),
            other => Err(DomainError::Validation(format!(
                "invalid danmaku mode: {other}"
            ))),
        }
    }
}

/// Deterministic 32-char hex index key for an item across SQLite, PostgreSQL, and MySQL.
pub fn compute_item_hash(
    media_kind: MediaKind,
    target_scope: InteractionTargetScope,
    target_key: &str,
) -> String {
    let raw = format!(
        "{}|{}|{}",
        media_kind.as_str(),
        target_scope.as_str(),
        target_key
    );
    sha256_hex(raw.as_bytes())[..32].to_string()
}

/// Deterministic 32-char hex index key for an item + sub-target (episode/chapter).
pub fn compute_target_hash(
    media_kind: MediaKind,
    target_scope: InteractionTargetScope,
    target_key: &str,
    sub_key: &str,
) -> String {
    let raw = format!(
        "{}|{}|{}|{}",
        media_kind.as_str(),
        target_scope.as_str(),
        target_key,
        sub_key
    );
    sha256_hex(raw.as_bytes())[..32].to_string()
}

pub fn normalize_target_key(raw: &str) -> DomainResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DomainError::Validation("target_key is required".into()));
    }
    if trimmed.chars().count() > MAX_TARGET_KEY_CHARS {
        return Err(DomainError::Validation(format!(
            "target_key exceeds maximum length of {MAX_TARGET_KEY_CHARS} characters"
        )));
    }
    Ok(trimmed.to_string())
}

pub fn normalize_sub_key(raw: Option<&str>) -> DomainResult<String> {
    let trimmed = raw.unwrap_or("").trim();
    if trimmed.chars().count() > MAX_SUB_KEY_CHARS {
        return Err(DomainError::Validation(format!(
            "sub_key exceeds maximum length of {MAX_SUB_KEY_CHARS} characters"
        )));
    }
    Ok(trimmed.to_string())
}

pub fn normalize_anchor_value(
    anchor_type: CommentAnchorType,
    raw: Option<&str>,
) -> DomainResult<String> {
    if anchor_type == CommentAnchorType::None {
        return Ok(String::new());
    }
    let trimmed = raw.unwrap_or("").trim();
    if trimmed.is_empty() {
        return Err(DomainError::Validation(
            "anchor_value is required when anchor_type is set".into(),
        ));
    }
    if trimmed.chars().count() > MAX_ANCHOR_VALUE_CHARS {
        return Err(DomainError::Validation(format!(
            "anchor_value exceeds maximum length of {MAX_ANCHOR_VALUE_CHARS} characters"
        )));
    }
    Ok(trimmed.to_string())
}

pub fn sanitize_comment_content(raw: &str) -> DomainResult<String> {
    let cleaned: String = raw
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|&c| c == '\n' || c == '\t' || !c.is_control())
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return Err(DomainError::Validation(
            "comment content cannot be empty".into(),
        ));
    }
    if trimmed.chars().count() > MAX_COMMENT_CONTENT_CHARS {
        return Err(DomainError::Validation(format!(
            "comment exceeds maximum length of {MAX_COMMENT_CONTENT_CHARS} characters"
        )));
    }
    Ok(trimmed.to_string())
}

pub fn sanitize_danmaku_text(raw: &str) -> DomainResult<String> {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return Err(DomainError::Validation(
            "danmaku text cannot be empty".into(),
        ));
    }
    if collapsed.chars().count() > MAX_DANMAKU_TEXT_CHARS {
        return Err(DomainError::Validation(format!(
            "danmaku exceeds maximum length of {MAX_DANMAKU_TEXT_CHARS} characters"
        )));
    }
    Ok(collapsed)
}

pub fn normalize_hex_color(raw: Option<&str>) -> String {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return "#FFFFFF".to_string();
    };
    let hex = s.strip_prefix('#').unwrap_or(s);
    if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return format!("#{}", hex.to_ascii_uppercase());
    }
    if hex.len() == 3 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        let b = hex.as_bytes();
        return format!(
            "#{}{}{}{}{}{}",
            (b[0] as char).to_ascii_uppercase(),
            (b[0] as char).to_ascii_uppercase(),
            (b[1] as char).to_ascii_uppercase(),
            (b[1] as char).to_ascii_uppercase(),
            (b[2] as char).to_ascii_uppercase(),
            (b[2] as char).to_ascii_uppercase(),
        );
    }
    "#FFFFFF".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaComment {
    pub id: Uuid,
    pub media_kind: MediaKind,
    pub target_scope: InteractionTargetScope,
    pub target_key: String,
    pub sub_key: String,
    pub anchor_type: CommentAnchorType,
    pub anchor_value: String,
    pub parent_id: Option<Uuid>,
    pub reply_to_user_name: Option<String>,
    pub user_id: UserId,
    pub author_name: String,
    pub content: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaDanmaku {
    pub id: Uuid,
    pub media_kind: MediaKind,
    pub target_scope: InteractionTargetScope,
    pub target_key: String,
    pub sub_key: String,
    pub anchor_ms: i64,
    pub page_index: Option<i64>,
    pub paragraph_index: Option<i64>,
    pub mode: DanmakuMode,
    pub color: String,
    pub text: String,
    pub user_id: UserId,
    pub author_name: String,
    pub created_at: Timestamp,
}

#[derive(Debug, Clone)]
pub struct CommentTargetQuery {
    pub media_kind: MediaKind,
    pub target_scope: InteractionTargetScope,
    pub target_key: String,
    /// When `Some(sub)`, matches exact `sub_key`; when `None`, returns all comments on the item.
    pub sub_key: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DanmakuTargetQuery {
    pub media_kind: MediaKind,
    pub target_scope: InteractionTargetScope,
    pub target_key: String,
    pub sub_key: String,
    pub page_index: Option<i64>,
}

/// Normalized target coordinate shared across comments, anchor counts, and danmaku.
#[derive(Debug, Clone)]
pub struct InteractionTargetRef {
    pub media_kind: MediaKind,
    pub target_scope: InteractionTargetScope,
    pub target_key: String,
    pub sub_key: String,
}

impl InteractionTargetRef {
    pub fn parse(
        media_kind: &str,
        target_scope: Option<&str>,
        target_key: &str,
        sub_key: Option<&str>,
    ) -> DomainResult<Self> {
        Ok(Self {
            media_kind: MediaKind::parse(media_kind)?,
            target_scope: target_scope
                .map(InteractionTargetScope::parse)
                .transpose()?
                .unwrap_or_default(),
            target_key: normalize_target_key(target_key)?,
            sub_key: normalize_sub_key(sub_key)?,
        })
    }
}

#[derive(Debug, Clone)]
pub struct BatchAnchorCountsQuery {
    pub media_kind: MediaKind,
    pub target_scope: InteractionTargetScope,
    pub target_key: String,
    pub sub_keys: Vec<String>,
    pub anchor_type: CommentAnchorType,
}

#[async_trait]
pub trait InteractionRepository: Send + Sync {
    async fn list_comments(&self, query: &CommentTargetQuery) -> DomainResult<Vec<MediaComment>>;
    async fn batch_anchor_counts(
        &self,
        query: &BatchAnchorCountsQuery,
    ) -> DomainResult<std::collections::HashMap<String, std::collections::HashMap<String, usize>>>;
    async fn find_comment_by_id(&self, id: Uuid) -> DomainResult<Option<MediaComment>>;
    async fn create_comment(&self, comment: &MediaComment) -> DomainResult<()>;
    async fn delete_comment_and_replies(&self, id: Uuid) -> DomainResult<()>;

    async fn list_danmaku(&self, query: &DanmakuTargetQuery) -> DomainResult<Vec<MediaDanmaku>>;
    async fn count_danmaku(&self, query: &DanmakuTargetQuery) -> DomainResult<usize>;
    async fn find_danmaku_by_id(&self, id: Uuid) -> DomainResult<Option<MediaDanmaku>>;
    async fn create_danmaku(&self, item: &MediaDanmaku) -> DomainResult<()>;
    async fn delete_danmaku(&self, id: Uuid) -> DomainResult<()>;

    async fn delete_all_by_user(&self, user_id: UserId) -> DomainResult<()>;
    async fn delete_all_by_item(
        &self,
        media_kind: MediaKind,
        target_scope: InteractionTargetScope,
        target_key: &str,
    ) -> DomainResult<()>;
}
