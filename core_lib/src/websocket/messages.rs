use crate::files::File;
use crate::jobs::Job;
use crate::metrics::MetricsSnapshot;
use crate::models::Item;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", content = "data")]
pub enum WebSocketMessage {
    Connected { connection_id: Uuid },
    Pong,
    ItemCreated(Item),
    ItemUpdated(Item),
    ItemDeleted { id: i64 },
    MetricsUpdate(MetricsSnapshot),
    FileUploaded(File),
    FileAttached(File),
    FileDeleted(File),
    JobStarted(Job),
    JobCompleted(Job),
    JobFailed(Job),
    JobCancelled(Job),
}

/// Who gets a message. It matches who may read the same thing over HTTP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Audience {
    Everyone,
    OwnerAndAdmins(i64),
    Admins,
}

impl WebSocketMessage {
    pub fn audience(&self) -> Audience {
        use WebSocketMessage::*;
        match self {
            Connected { .. }
            | Pong
            | ItemCreated(_)
            | ItemUpdated(_)
            | ItemDeleted { .. }
            | MetricsUpdate(_) => Audience::Everyone,
            FileUploaded(file) | FileAttached(file) | FileDeleted(file) => {
                Audience::OwnerAndAdmins(file.uploaded_by)
            }
            JobStarted(_) | JobCompleted(_) | JobFailed(_) | JobCancelled(_) => Audience::Admins,
        }
    }
}

/// The one thing a client can say.
#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
pub enum ClientMessage {
    Ping,
}
