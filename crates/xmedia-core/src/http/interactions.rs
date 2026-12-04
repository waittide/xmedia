use std::sync::Arc;

use axum::extract::{FromRef, Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get};
use axum::{Json, Router};
use uuid::Uuid;

use crate::application::auth::AuthService;
use crate::application::interactions::{
    BatchAnchorCountsDto, BatchAnchorCountsInput, CreateLocalCommentInput, CreateLocalDanmakuInput,
    InteractionService, ListLocalCommentsQuery, ListLocalDanmakuQuery, LocalCommentDto,
    LocalCommentsPageDto, LocalDanmakuDto, LocalDanmakuListDto,
};
use crate::http::{ApiResult, WebAuth};

#[derive(Clone)]
struct InteractionsHttpState {
    auth: Arc<AuthService>,
    service: Arc<InteractionService>,
}

impl FromRef<InteractionsHttpState> for Arc<AuthService> {
    fn from_ref(state: &InteractionsHttpState) -> Self {
        state.auth.clone()
    }
}

impl FromRef<InteractionsHttpState> for Arc<InteractionService> {
    fn from_ref(state: &InteractionsHttpState) -> Self {
        state.service.clone()
    }
}

/// Routes (nested at `/api/v1/interactions`):
///
/// * `GET    /comments`        list local comments (paginated, optional anchor filter)
/// * `POST   /comments`        create a local comment or threaded reply
/// * `DELETE /comments/{id}`   delete own comment (or any comment as admin)
/// * `GET    /danmaku`         list local danmaku for target (+ optional page_index)
/// * `POST   /danmaku`         create a local danmaku entry
/// * `DELETE /danmaku/{id}`    delete own danmaku (or any as admin)
pub fn interactions_router(auth: Arc<AuthService>, service: Arc<InteractionService>) -> Router {
    let state = InteractionsHttpState { auth, service };
    Router::new()
        .route("/comments", get(list_comments).post(create_comment))
        .route("/comments/anchor-counts", get(batch_anchor_counts))
        .route("/comments/{id}", delete(delete_comment))
        .route("/danmaku", get(list_danmaku).post(create_danmaku))
        .route("/danmaku/{id}", delete(delete_danmaku))
        .with_state(state)
}

async fn list_comments(
    State(svc): State<Arc<InteractionService>>,
    WebAuth(user): WebAuth,
    Query(query): Query<ListLocalCommentsQuery>,
) -> ApiResult<Json<LocalCommentsPageDto>> {
    Ok(Json(svc.list_comments(&user, query).await?))
}

async fn batch_anchor_counts(
    State(svc): State<Arc<InteractionService>>,
    WebAuth(user): WebAuth,
    Query(query): Query<BatchAnchorCountsInput>,
) -> ApiResult<Json<BatchAnchorCountsDto>> {
    Ok(Json(svc.batch_anchor_counts(&user, query).await?))
}

async fn create_comment(
    State(svc): State<Arc<InteractionService>>,
    WebAuth(user): WebAuth,
    Json(input): Json<CreateLocalCommentInput>,
) -> ApiResult<(StatusCode, Json<LocalCommentDto>)> {
    let created = svc.create_comment(&user, input).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn delete_comment(
    State(svc): State<Arc<InteractionService>>,
    WebAuth(user): WebAuth,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    svc.delete_comment(&user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_danmaku(
    State(svc): State<Arc<InteractionService>>,
    WebAuth(user): WebAuth,
    Query(query): Query<ListLocalDanmakuQuery>,
) -> ApiResult<Json<LocalDanmakuListDto>> {
    Ok(Json(svc.list_danmaku(&user, query).await?))
}

async fn create_danmaku(
    State(svc): State<Arc<InteractionService>>,
    WebAuth(user): WebAuth,
    Json(input): Json<CreateLocalDanmakuInput>,
) -> ApiResult<(StatusCode, Json<LocalDanmakuDto>)> {
    let created = svc.create_danmaku(&user, input).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn delete_danmaku(
    State(svc): State<Arc<InteractionService>>,
    WebAuth(user): WebAuth,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    svc.delete_danmaku(&user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
