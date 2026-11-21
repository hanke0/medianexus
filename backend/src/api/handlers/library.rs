use crate::domain::library::{self, LibraryPage};
use crate::error::AppResult;
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::header,
    response::IntoResponse,
    Json,
};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct LibraryQuery {
    pub media_type: Option<String>,
    pub source: Option<String>,
    pub q: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: i64,
    #[serde(default)]
    pub offset: i64,
}

fn default_limit() -> i64 {
    60
}

#[utoipa::path(
    get,
    path = "/library/items",
    tag = "Library",
    params(
        ("media_type" = Option<String>, Query, description = "movie | tv"),
        ("source" = Option<String>, Query, description = "plex | jellyfin"),
        ("q" = Option<String>, Query, description = "title keyword"),
        ("limit" = Option<i64>, Query, description = "page size"),
        ("offset" = Option<i64>, Query, description = "offset")
    ),
    responses((status = 200, body = LibraryPage)),
    security(("bearer_auth" = []))
)]
pub async fn list_items(
    State(state): State<AppState>,
    Query(q): Query<LibraryQuery>,
) -> AppResult<Json<LibraryPage>> {
    Ok(Json(
        library::list(
            &state,
            q.media_type.as_deref().filter(|s| !s.is_empty()),
            q.source.as_deref().filter(|s| !s.is_empty()),
            q.q.as_deref(),
            q.limit,
            q.offset,
        )
        .await?,
    ))
}

/// Unauthenticated so `<img>` tags can load it; ids are random per catalog sync.
#[utoipa::path(
    get,
    path = "/library/posters/{id}",
    tag = "Library",
    params(("id" = String, Path, description = "library item id")),
    responses((status = 200, content_type = "image/*", description = "poster image"))
)]
pub async fn poster(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    let (content_type, bytes) = library::poster(&state, &id).await?;
    Ok((
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "public, max-age=86400".to_string()),
        ],
        bytes,
    ))
}
