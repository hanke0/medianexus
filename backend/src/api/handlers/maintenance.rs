use crate::api::middleware::auth::AuthContext;
use crate::domain::maintenance::{self, MaintenanceJob, MaintenanceToolDto};
use crate::error::{ApiErrorBody, AppResult};
use crate::state::AppState;
use axum::{
    extract::State,
    http::StatusCode,
    Extension, Json,
};
use serde::Deserialize;
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
pub struct RunToolRequest {
    pub tool: String,
}

#[utoipa::path(
    get,
    path = "/maintenance/tools",
    tag = "Maintenance",
    responses((status = 200, body = [MaintenanceToolDto])),
    security(("bearer_auth" = []))
)]
pub async fn list_tools(
    Extension(AuthContext(user)): Extension<AuthContext>,
) -> AppResult<Json<Vec<MaintenanceToolDto>>> {
    if !user.is_admin() {
        return Err(crate::error::AppError::Forbidden("admin only".into()));
    }
    Ok(Json(maintenance::list_tools()))
}

#[utoipa::path(
    post,
    path = "/maintenance/run",
    tag = "Maintenance",
    request_body = RunToolRequest,
    responses(
        (status = 202, body = MaintenanceJob),
        (status = 409, body = ApiErrorBody, description = "tool already running")
    ),
    security(("bearer_auth" = []))
)]
pub async fn run_tool(
    State(state): State<AppState>,
    Extension(AuthContext(user)): Extension<AuthContext>,
    Json(req): Json<RunToolRequest>,
) -> AppResult<(StatusCode, Json<MaintenanceJob>)> {
    let job = maintenance::start_tool(&state, &user, req.tool.trim())?;
    Ok((StatusCode::ACCEPTED, Json(job)))
}

#[utoipa::path(
    get,
    path = "/maintenance/jobs",
    tag = "Maintenance",
    responses((status = 200, body = [MaintenanceJob])),
    security(("bearer_auth" = []))
)]
pub async fn list_jobs(
    State(state): State<AppState>,
    Extension(AuthContext(user)): Extension<AuthContext>,
) -> AppResult<Json<Vec<MaintenanceJob>>> {
    Ok(Json(maintenance::list_jobs(&state, &user)?))
}
