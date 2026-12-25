use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Extension,
};
use serde_json::json;
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    error::{AppError, Result},
    extractors::{Json, Path, Query},
    handlers::download::stream_file,
    jobs::{Job, JobCounts, JobListQuery, JobListResponse, JobRequest, JobStatus},
    models::ApiResponse,
    AppState,
};

const KEEP_FINISHED_DAYS: i64 = 30;

pub async fn submit_job(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(request): Json<JobRequest>,
) -> Result<impl IntoResponse> {
    let job = state.job_queue.submit_job(&request, user.user_id).await?;
    Ok((StatusCode::CREATED, Json(ApiResponse::success(job))))
}

pub async fn list_jobs(
    State(state): State<AppState>,
    Query(query): Query<JobListQuery>,
) -> Result<Json<ApiResponse<JobListResponse>>> {
    Ok(Json(ApiResponse::success(
        state.job_queue.list_jobs(&query).await?,
    )))
}

pub async fn get_job(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<ApiResponse<Job>>> {
    Ok(Json(ApiResponse::success(
        state.job_queue.get_job(id).await?,
    )))
}

pub async fn get_queue_stats(
    State(state): State<AppState>,
) -> Result<Json<ApiResponse<JobCounts>>> {
    Ok(Json(ApiResponse::success(state.job_queue.counts().await?)))
}

pub async fn download_job(State(state): State<AppState>, Path(id): Path<Uuid>) -> Result<Response> {
    let job = state.job_queue.get_job(id).await?;
    if job.status != JobStatus::Completed {
        return Err(AppError::Rejected(
            StatusCode::CONFLICT,
            format!("There's no file, the job is {:?}", job.status),
        ));
    }
    let JobRequest::BulkExport { format } = job.request;
    stream_file(
        &state.job_queue.file(&job),
        &job.file_name(),
        format.content_type(),
    )
    .await
}

pub async fn cancel_job(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<ApiResponse<Job>>> {
    match state.job_queue.cancel_job(id).await? {
        Some(job) => Ok(Json(ApiResponse::success(job))),
        None => {
            let job = state.job_queue.get_job(id).await?;
            Err(AppError::Rejected(
                StatusCode::CONFLICT,
                format!("The job is already {:?}", job.status),
            ))
        }
    }
}

pub async fn cleanup_jobs(State(state): State<AppState>) -> Result<impl IntoResponse> {
    let deleted = state.job_queue.cleanup_old_jobs(KEEP_FINISHED_DAYS).await?;
    Ok(Json(ApiResponse::success(
        json!({ "deleted_count": deleted }),
    )))
}
