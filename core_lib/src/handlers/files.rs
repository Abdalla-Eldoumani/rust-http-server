use axum::{
    extract::{multipart::MultipartRejection, Multipart, State},
    http::{
        header::{CONTENT_DISPOSITION, CONTENT_TYPE},
        HeaderValue, StatusCode,
    },
    response::{IntoResponse, Response},
    Extension,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    error::{AppError, Result},
    extractors::{Json, Path, Query},
    files::{File, FileListQuery, FileListResponse},
    handlers::download::attachment,
    AppState,
};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileUploadQuery {
    item_id: Option<i64>,
}

pub async fn upload_file(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(query): Query<FileUploadQuery>,
    multipart: std::result::Result<Multipart, MultipartRejection>,
) -> Result<(StatusCode, Json<File>)> {
    let mut multipart = multipart?;
    while let Some(field) = multipart.next_field().await? {
        if field.name() != Some("file") {
            continue;
        }
        let name = field.file_name().unwrap_or("").to_string();
        let data = field.bytes().await?;
        let file = state
            .file_manager
            .store(name, data, query.item_id, &user)
            .await?;
        return Ok((StatusCode::CREATED, Json(file)));
    }
    Err(AppError::BadRequest(
        "The form needs a field called file".into(),
    ))
}

/// For showing a file in a page. What a browser might run goes out as a download instead.
pub async fn serve_file(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> Result<Response> {
    let (file, data) = state.file_manager.read(id, &user).await?;
    let harmless = ["image/", "text/plain", "application/pdf"]
        .iter()
        .any(|kind| file.content_type.starts_with(kind));
    let disposition = if harmless {
        HeaderValue::from_static("inline")
    } else {
        attachment(&file.original_filename)
    };
    respond_with(&file, data, disposition)
}

pub async fn download_file(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> Result<Response> {
    let (file, data) = state.file_manager.read(id, &user).await?;
    respond_with(&file, data, attachment(&file.original_filename))
}

fn respond_with(file: &File, data: Vec<u8>, disposition: HeaderValue) -> Result<Response> {
    let content_type = HeaderValue::from_str(&file.content_type)
        .map_err(|e| AppError::Internal(format!("content type of {}: {e}", file.id)))?;
    Ok((
        [
            (CONTENT_TYPE, content_type),
            (CONTENT_DISPOSITION, disposition),
        ],
        data,
    )
        .into_response())
}

pub async fn get_file_info(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> Result<Json<File>> {
    Ok(Json(state.file_manager.get(id, &user).await?))
}

pub async fn list_files(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(query): Query<FileListQuery>,
) -> Result<Json<FileListResponse>> {
    Ok(Json(state.file_manager.list(&query, &user).await?))
}

pub async fn get_item_files(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(item_id): Path<i64>,
) -> Result<Json<FileListResponse>> {
    let item = state.item_service.get(item_id).await?;
    let query = FileListQuery {
        item_id: Some(item.id),
        ..FileListQuery::default()
    };
    Ok(Json(state.file_manager.list(&query, &user).await?))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssociateFileRequest {
    item_id: Option<i64>,
}

pub async fn associate_file_with_item(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(request): Json<AssociateFileRequest>,
) -> Result<Json<File>> {
    Ok(Json(
        state
            .file_manager
            .attach(id, request.item_id, &user)
            .await?,
    ))
}

pub async fn delete_file(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode> {
    state.file_manager.delete(id, &user).await?;
    Ok(StatusCode::NO_CONTENT)
}
