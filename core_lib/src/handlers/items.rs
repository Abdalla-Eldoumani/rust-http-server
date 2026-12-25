use axum::{
    body::{Body, Bytes},
    http::{
        header::{CONTENT_DISPOSITION, CONTENT_TYPE},
        HeaderValue, StatusCode,
    },
    response::{IntoResponse, Response},
    Extension,
};
use futures_util::stream;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    auth::AuthUser,
    error::{AppError, Result},
    export::ExportFormat,
    extractors::{Json, Path, Query},
    handlers::download::attachment,
    middleware::logging::ClientAddress,
    models::{ApiResponse, Item, ItemChanges, NewItem},
    search::SearchQuery,
    AppState,
};
use axum::extract::State;

const EXPORT_PAGE: u32 = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    V1,
    V2,
}

impl Version {
    fn label(self) -> Option<&'static str> {
        (self == Version::V2).then_some("2.0")
    }

    /// v2 puts the item one level down, beside the version.
    fn item(self, item: Item) -> Response {
        match self {
            Version::V1 => Json(ApiResponse::success(item)).into_response(),
            Version::V2 => Json(ApiResponse::success(
                json!({ "api_version": self.label(), "item": item }),
            ))
            .into_response(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ItemPage {
    #[serde(skip_serializing_if = "Option::is_none")]
    api_version: Option<&'static str>,
    items: Vec<Item>,
    count: usize,
    page: u32,
    page_size: u32,
    offset: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageQuery {
    page: Option<u32>,
    page_size: Option<u32>,
}

pub async fn list(
    State(state): State<AppState>,
    Extension(version): Extension<Version>,
    Query(query): Query<PageQuery>,
) -> Result<Json<ApiResponse<ItemPage>>> {
    let page = query.page.unwrap_or(1);
    let page_size = query.page_size.unwrap_or(50);
    if page == 0 || !(1..=100).contains(&page_size) {
        return Err(AppError::BadRequest(
            "page starts at 1 and page_size goes from 1 to 100".into(),
        ));
    }

    let offset = i64::from(page - 1) * i64::from(page_size);
    let items = state.item_service.list(page_size, offset).await?;
    Ok(Json(ApiResponse::success(ItemPage {
        api_version: version.label(),
        count: items.len(),
        items,
        page,
        page_size,
        offset,
    })))
}

pub async fn get(
    State(state): State<AppState>,
    Extension(version): Extension<Version>,
    Path(id): Path<i64>,
) -> Result<Response> {
    Ok(version.item(state.item_service.get(id).await?))
}

pub async fn create(
    State(state): State<AppState>,
    Extension(version): Extension<Version>,
    Extension(user): Extension<AuthUser>,
    Json(item): Json<NewItem>,
) -> Result<impl IntoResponse> {
    let item = state.item_service.create(item, user.user_id).await?;
    Ok((StatusCode::CREATED, version.item(item)))
}

pub async fn replace(
    State(state): State<AppState>,
    Extension(version): Extension<Version>,
    Path(id): Path<i64>,
    Json(item): Json<NewItem>,
) -> Result<Response> {
    Ok(version.item(state.item_service.update(id, item.into()).await?))
}

pub async fn patch(
    State(state): State<AppState>,
    Extension(version): Extension<Version>,
    Path(id): Path<i64>,
    Json(changes): Json<ItemChanges>,
) -> Result<Response> {
    Ok(version.item(state.item_service.update(id, changes).await?))
}

pub async fn delete(State(state): State<AppState>, Path(id): Path<i64>) -> Result<StatusCode> {
    state.item_service.delete(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn search(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> Result<impl IntoResponse> {
    Ok(Json(ApiResponse::success(
        state.search_engine.search(&query).await?,
    )))
}

pub async fn stats(State(state): State<AppState>) -> Result<impl IntoResponse> {
    Ok(Json(ApiResponse::success(
        json!({ "total_items": state.item_service.count().await? }),
    )))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportQuery {
    #[serde(default)]
    format: ExportFormat,
}

/// Reads the table a page after another while it sends, so a big table doesn't have to fit in
/// memory. If a page fails the connection is cut, and the client can tell the file isn't whole.
pub async fn export(
    State(state): State<AppState>,
    Extension(ClientAddress(address)): Extension<ClientAddress>,
    Query(query): Query<ExportQuery>,
) -> Result<Response> {
    let slot = state.export_slots.take(address).ok_or_else(|| {
        AppError::Rejected(
            StatusCode::TOO_MANY_REQUESTS,
            "Let your other exports finish first".into(),
        )
    })?;
    let format = query.format;
    let start = stream::iter([Ok(Bytes::from_static(format.start().as_bytes()))]);

    let items = state.item_service.clone();
    let pages = stream::try_unfold(Some((0, true)), move |position| {
        let _held_while_sending = &slot;
        let items = items.clone();
        async move {
            let Some((last_id, first)) = position else {
                return Ok(None);
            };
            let page = items.after(last_id, EXPORT_PAGE).await?;
            Ok::<_, AppError>(Some(match page.last() {
                Some(last) => (
                    Bytes::from(format.page(&page, first)?),
                    Some((last.id, false)),
                ),
                None => (Bytes::from_static(format.end(first).as_bytes()), None),
            }))
        }
    });

    let headers = [
        (
            CONTENT_TYPE,
            HeaderValue::from_static(format.content_type()),
        ),
        (
            CONTENT_DISPOSITION,
            attachment(&format!("items_export.{}", format.extension())),
        ),
    ];
    Ok((
        headers,
        Body::from_stream(stream::StreamExt::chain(start, pages)),
    )
        .into_response())
}
