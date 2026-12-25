use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::ws::{close_code, CloseFrame, Message, Utf8Bytes, WebSocket};
use futures_util::{SinkExt, StreamExt};
use time::OffsetDateTime;
use tokio::sync::{mpsc, RwLock};
use tokio::time::{interval_at, sleep, timeout, Instant};
use tracing::{debug, error};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::slots::{Slot, Slots};
use crate::websocket::messages::{Audience, ClientMessage, WebSocketMessage};

const MAX_PER_ADDRESS: usize = 20;
/// Messages waiting for one client. A client that falls further behind is cut off.
const QUEUE: usize = 64;
const PING_EVERY: Duration = Duration::from_secs(30);
/// Two pings without an answer.
const MAX_SILENCE: Duration = Duration::from_secs(65);

#[derive(Debug)]
pub struct WebSocketConnection {
    pub id: Uuid,
    pub user: Option<AuthUser>,
    pub sender: mpsc::Sender<Utf8Bytes>,
}

impl WebSocketConnection {
    pub fn new(user: Option<AuthUser>, sender: mpsc::Sender<Utf8Bytes>) -> Self {
        Self {
            id: Uuid::new_v4(),
            user,
            sender,
        }
    }

    /// False when the client's queue is full or it has gone.
    fn send(&self, message: Utf8Bytes) -> bool {
        self.sender.try_send(message).is_ok()
    }

    fn may_see(&self, audience: Audience) -> bool {
        match (audience, &self.user) {
            (Audience::Everyone, _) => true,
            (_, None) => false,
            (Audience::Admins, Some(user)) => user.is_admin(),
            (Audience::OwnerAndAdmins(owner), Some(user)) => {
                user.is_admin() || user.user_id == owner
            }
        }
    }
}

#[derive(Clone)]
pub struct WebSocketManager {
    connections: Arc<RwLock<HashMap<Uuid, WebSocketConnection>>>,
    slots: Slots,
}

impl Default for WebSocketManager {
    fn default() -> Self {
        Self {
            connections: Arc::default(),
            slots: Slots::new(MAX_PER_ADDRESS),
        }
    }
}

impl WebSocketManager {
    pub fn reserve(&self, address: IpAddr) -> Option<Slot> {
        self.slots.take(address)
    }

    pub async fn add_connection(&self, connection: WebSocketConnection) {
        self.connections
            .write()
            .await
            .insert(connection.id, connection);
    }

    pub async fn remove_connection(&self, connection_id: &Uuid) {
        self.connections.write().await.remove(connection_id);
    }

    pub async fn connection_count(&self) -> usize {
        self.connections.read().await.len()
    }

    pub async fn broadcast(&self, message: WebSocketMessage) {
        let Some(text) = to_text(&message) else {
            return;
        };
        let audience = message.audience();
        self.connections
            .write()
            .await
            .retain(|_, connection| !connection.may_see(audience) || connection.send(text.clone()));
    }

    /// Taking a connection off the list ends it: its queue closes, and the sending half stops.
    pub async fn disconnect_user(&self, user_id: i64) {
        self.connections.write().await.retain(|_, connection| {
            connection
                .user
                .as_ref()
                .is_none_or(|user| user.user_id != user_id)
        });
    }

    pub async fn disconnect_all(&self) {
        self.connections.write().await.clear();
    }

    pub async fn handle_connection(&self, socket: WebSocket, user: Option<AuthUser>, _slot: Slot) {
        let (mut sender, mut receiver) = socket.split();
        let (tx, mut rx) = mpsc::channel(QUEUE);

        let token_expires = user.as_ref().map(|user| user.token_expires);
        let connection = WebSocketConnection::new(user, tx);
        let connection_id = connection.id;
        if let Some(hello) = to_text(&WebSocketMessage::Connected { connection_id }) {
            connection.send(hello);
        }
        self.add_connection(connection).await;

        let outgoing = async {
            let mut ping = interval_at(Instant::now() + PING_EVERY, PING_EVERY);
            loop {
                let message = tokio::select! {
                    text = rx.recv() => match text {
                        Some(text) => Message::Text(text),
                        None => break,
                    },
                    _ = ping.tick() => Message::Ping(Bytes::new()),
                };
                if sender.send(message).await.is_err() {
                    return;
                }
            }
            let goodbye = CloseFrame {
                code: close_code::POLICY,
                reason: "disconnected by the server".into(),
            };
            let _ = sender.send(Message::Close(Some(goodbye))).await;
        };

        let incoming = async {
            while let Ok(Some(Ok(message))) = timeout(MAX_SILENCE, receiver.next()).await {
                let Message::Text(text) = message else {
                    continue;
                };
                if let Ok(ClientMessage::Ping) = serde_json::from_str(&text) {
                    let connections = self.connections.read().await;
                    if let (Some(connection), Some(pong)) = (
                        connections.get(&connection_id),
                        to_text(&WebSocketMessage::Pong),
                    ) {
                        connection.send(pong);
                    }
                }
            }
        };

        // Off the list first, so the sending half still gets to say goodbye.
        let expiry = async {
            match token_expires {
                Some(at) => {
                    sleep(
                        (at - OffsetDateTime::now_utc())
                            .try_into()
                            .unwrap_or_default(),
                    )
                    .await
                }
                None => std::future::pending().await,
            }
            self.remove_connection(&connection_id).await;
            std::future::pending::<()>().await
        };

        tokio::select! {
            _ = outgoing => debug!(%connection_id, "WebSocket closed by the server"),
            _ = incoming => debug!(%connection_id, "WebSocket closed by the client"),
            _ = expiry => {}
        }
        self.remove_connection(&connection_id).await;
    }
}

fn to_text(message: &WebSocketMessage) -> Option<Utf8Bytes> {
    serde_json::to_string(message)
        .inspect_err(|e| error!("WebSocket message: {e}"))
        .ok()
        .map(Utf8Bytes::from)
}
