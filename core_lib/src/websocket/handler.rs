use axum::{
    extract::{
        ws::{rejection::WebSocketUpgradeRejection, WebSocketUpgrade},
        Extension, State,
    },
    http::{header::SEC_WEBSOCKET_PROTOCOL, HeaderMap, StatusCode},
    response::Response,
};

use crate::error::{AppError, Result};
use crate::middleware::{auth::bearer_token, logging::ClientAddress};
use crate::AppState;

const MAX_MESSAGE: usize = 4096;

/// Works without a token, for the events that are public anyway. A token that is there has to be good.
pub async fn websocket_handler(
    State(state): State<AppState>,
    Extension(ClientAddress(address)): Extension<ClientAddress>,
    headers: HeaderMap,
    ws: std::result::Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Result<Response> {
    let ws = ws?;
    let user = match bearer_token(&headers).or_else(|| protocol_token(&headers)) {
        Some(token) => Some(state.auth_service.authenticate(token).await?),
        None => None,
    };
    let manager = state.websocket_manager;
    let place = manager.reserve(address).ok_or_else(|| {
        AppError::Rejected(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many WebSockets from your address".into(),
        )
    })?;

    Ok(ws
        .protocols(["bearer"])
        .max_message_size(MAX_MESSAGE)
        .max_frame_size(MAX_MESSAGE)
        .on_upgrade(
            move |socket| async move { manager.handle_connection(socket, user, place).await },
        ))
}

/// A browser can't set headers on a WebSocket, but it can offer protocols: `new WebSocket(url,
/// ["bearer", token])`. In the URL the token would end up in logs and history.
fn protocol_token(headers: &HeaderMap) -> Option<&str> {
    let (scheme, token) = headers
        .get(SEC_WEBSOCKET_PROTOCOL)?
        .to_str()
        .ok()?
        .split_once(',')?;
    (scheme.trim() == "bearer").then(|| token.trim())
}
