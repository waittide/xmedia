use std::collections::BTreeMap;

use jiff::Timestamp;
use uuid::Uuid;

use crate::domain::library::{LibraryKind, LibrarySettings, ScanStatus};
use crate::domain::online_item::OnlineItemProgress;
use crate::domain::user::UserPreferences;

#[derive(Debug, toasty::Model)]
#[table = "users"]
pub(crate) struct UserModel {
    #[key]
    pub id: Uuid,

    #[unique]
    pub username: String,

    pub display_name: String,
    pub password_hash: String,
    pub subsonic_secret_enc: String,

    #[unique]
    pub api_key: String,

    pub role: String,
    pub is_active: bool,

    #[column(type = text)]
    pub preferences: toasty::Json<UserPreferences>,

    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Debug, toasty::Model)]
#[table = "libraries"]
pub(crate) struct LibraryModel {
    #[key]
    pub id: Uuid,

    pub name: String,
    #[column(type = text)]
    pub localized_names: Option<toasty::Json<BTreeMap<String, String>>>,

    #[index]
    pub media_kind: String,

    #[index]
    pub is_managed: bool,

    #[column(type = text)]
    pub kind: toasty::Json<LibraryKind>,

    #[column(type = text)]
    pub settings: Option<toasty::Json<LibrarySettings>>,

    #[column(type = text)]
    pub scan_status: toasty::Json<ScanStatus>,

    pub last_scanned_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Debug, toasty::Model)]
#[table = "online_library_items"]
pub(crate) struct OnlineLibraryItemModel {
    #[key]
    pub id: Uuid,

    #[index]
    pub user_id: Uuid,

    #[index]
    pub media_kind: String,

    pub source_kind: String,
    pub source_id: String,

    #[column(type = text)]
    pub item_key: String,

    pub title: String,
    pub subtitle: Option<String>,

    #[column(type = text)]
    pub cover_url: Option<String>,

    #[column(type = text)]
    pub intro: Option<String>,

    pub kind: Option<String>,

    #[column(type = text)]
    pub extra: toasty::Json<serde_json::Value>,

    pub favorite: bool,
    pub favorited_at: Option<Timestamp>,

    #[column(type = text)]
    pub progress: toasty::Json<Option<OnlineItemProgress>>,

    pub progress_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Debug, toasty::Model)]
#[table = "user_activity_daily"]
pub(crate) struct UserActivityDailyModel {
    #[key]
    pub id: Uuid,

    #[index]
    pub user_id: Uuid,

    #[index]
    pub media_kind: String,

    #[index]
    pub activity_date: String,

    pub duration_secs: i64,
    pub active_sessions: i64,
    pub last_item_title: Option<String>,
    pub updated_at: Timestamp,
}

#[derive(Debug, toasty::Model)]
#[table = "user_media_bindings"]
pub(crate) struct UserMediaBindingModel {
    #[key]
    pub id: Uuid,

    #[index]
    pub user_id: Uuid,

    #[index]
    pub media_kind: String,

    #[index]
    pub item_id: Uuid,

    pub created_at: Timestamp,
}

#[derive(Debug, toasty::Model)]
#[table = "user_plugins"]
pub(crate) struct UserPluginModel {
    #[key]
    pub id: Uuid,

    #[index]
    pub user_id: Uuid,

    #[index]
    pub media_kind: String,

    pub name: String,
    pub source_url: String,
    pub group_name: String,
    pub enabled: bool,
    pub weight: i64,

    #[column(type = text)]
    pub raw_source: String,

    #[column(type = text)]
    pub runtime_state: toasty::Json<serde_json::Value>,

    pub last_test_ok: Option<bool>,
    pub last_test_msg: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Debug, toasty::Model)]
#[table = "sync_records"]
pub(crate) struct SyncRecordModel {
    #[key]
    pub id: Uuid,

    #[index]
    pub user_id: Uuid,

    #[index]
    pub scope: String,

    pub entity_key: String,
    pub seq: i64,
    pub updated_at: Timestamp,
    pub deleted: bool,
    pub device_id: String,

    #[column(type = text)]
    pub payload: toasty::Json<serde_json::Value>,

    pub applied_locally: bool,
}

#[derive(Debug, toasty::Model)]
#[table = "media_comments"]
pub(crate) struct MediaCommentModel {
    #[key]
    pub id: Uuid,

    #[index]
    pub media_kind: String,

    pub target_scope: String,

    #[index]
    pub item_hash: String,

    #[index]
    pub target_hash: String,

    #[column(type = text)]
    pub target_key: String,

    #[column(type = text)]
    pub sub_key: String,

    pub anchor_type: String,
    pub anchor_value: String,

    #[index]
    pub parent_id: Option<Uuid>,

    pub reply_to_user_name: Option<String>,

    #[index]
    pub user_id: Uuid,

    pub author_name: String,

    #[column(type = text)]
    pub content: String,

    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Debug, toasty::Model)]
#[table = "media_danmaku"]
pub(crate) struct MediaDanmakuModel {
    #[key]
    pub id: Uuid,

    #[index]
    pub media_kind: String,

    pub target_scope: String,

    #[index]
    pub item_hash: String,

    #[index]
    pub target_hash: String,

    #[column(type = text)]
    pub target_key: String,

    #[column(type = text)]
    pub sub_key: String,

    pub anchor_ms: i64,
    pub page_index: Option<i64>,
    pub paragraph_index: Option<i64>,
    pub mode: String,
    pub color: String,

    #[column(type = text)]
    pub text: String,

    #[index]
    pub user_id: Uuid,

    pub author_name: String,
    pub created_at: Timestamp,
}

#[derive(Debug, toasty::Model)]
#[table = "scrape_review_items"]
pub(crate) struct ScrapeReviewItemModel {
    #[key]
    pub id: Uuid,

    #[index]
    pub media_kind: String,

    #[index]
    pub entity_key: String,

    pub entity_kind: String,
    pub entity_id: Uuid,

    #[index]
    pub library_id: Uuid,

    pub library_name: String,
    pub current_title: String,
    pub current_subtitle: Option<String>,

    #[column(type = text)]
    pub payload_json: String,

    pub confidence_score: i64,
    pub confidence_tier: String,
    pub write_sidecar_default: bool,
    pub created_at: Timestamp,
}

#[derive(Debug, toasty::Model)]
#[table = "media_scrape_states"]
pub(crate) struct MediaScrapeStateModel {
    #[key]
    pub entity_key: String,

    #[index]
    pub media_kind: String,

    pub entity_kind: String,

    #[index]
    pub entity_id: Uuid,

    #[index]
    pub library_id: Uuid,

    #[column(type = text)]
    pub external_ids: toasty::Json<BTreeMap<String, String>>,

    #[column(type = text)]
    pub locked_fields: toasty::Json<Vec<String>>,

    pub last_scraped_at: Option<Timestamp>,
    pub updated_at: Timestamp,
}
