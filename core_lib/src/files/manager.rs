use super::models::{File, FileListQuery, FileListResponse};
use super::repository::FileRepository;
use super::types::FileType;
use crate::auth::AuthUser;
use crate::config::FileConfig;
use crate::error::Result;
use crate::files::create_private_dir;
use crate::validation::check_text;
use crate::websocket::{WebSocketManager, WebSocketMessage};
use axum::body::Bytes;
use std::path::Path;
use std::sync::Arc;
use time::OffsetDateTime;
use tokio::{fs, io::AsyncWriteExt};
use tracing::warn;
use uuid::Uuid;

#[derive(Clone)]
pub struct FileManager {
    files: FileRepository,
    websockets: WebSocketManager,
    directory: Arc<Path>,
    bytes_per_user: u64,
}

impl FileManager {
    pub fn new(files: FileRepository, websockets: WebSocketManager, config: &FileConfig) -> Self {
        Self {
            files,
            websockets,
            directory: config.upload_dir.as_path().into(),
            bytes_per_user: config.megabytes_per_user * 1024 * 1024,
        }
    }

    /// The name on disk is one the server makes up. The user's name is only ever shown back.
    pub async fn store(
        &self,
        name: String,
        data: Bytes,
        item_id: Option<i64>,
        user: &AuthUser,
    ) -> Result<File> {
        check_text("The file name", &name, 1..=255)?;
        let file_type = FileType::of(&name, &data)?;

        let now = OffsetDateTime::now_utc();
        let id = Uuid::new_v4().to_string();
        let filename = format!("{id}.{}", file_type.extension);
        let folder = self
            .directory
            .join(format!("{}/{:02}", now.year(), u8::from(now.month())));
        let file = File {
            path: folder.join(&filename).to_string_lossy().into_owned(),
            id,
            filename,
            original_filename: name,
            content_type: file_type.content_type.into(),
            size: data.len() as i64,
            uploaded_by: user.user_id,
            created_at: now,
            item_id,
        };

        // A task of its own, because a client that hangs up would leave a file no row knows about.
        let this = self.clone();
        tokio::spawn(async move {
            create_private_dir(&folder)?;
            let saved = async {
                write(&file.path, &data).await?;
                this.files.create(&file, this.bytes_per_user).await
            };
            if let Err(e) = saved.await {
                remove(&file.path).await;
                return Err(e);
            }
            this.websockets
                .broadcast(WebSocketMessage::FileUploaded(file.clone()))
                .await;
            Ok(file)
        })
        .await?
    }

    pub async fn get(&self, id: Uuid, user: &AuthUser) -> Result<File> {
        self.files.get(id, user).await
    }

    pub async fn read(&self, id: Uuid, user: &AuthUser) -> Result<(File, Vec<u8>)> {
        let file = self.files.get(id, user).await?;
        let data = fs::read(&file.path).await?;
        Ok((file, data))
    }

    pub async fn list(&self, query: &FileListQuery, user: &AuthUser) -> Result<FileListResponse> {
        self.files.list(query, user).await
    }

    pub async fn attach(&self, id: Uuid, item_id: Option<i64>, user: &AuthUser) -> Result<File> {
        let file = self.files.attach(id, item_id, user).await?;
        self.websockets
            .broadcast(WebSocketMessage::FileAttached(file.clone()))
            .await;
        Ok(file)
    }

    pub async fn delete(&self, id: Uuid, user: &AuthUser) -> Result<()> {
        let (this, user) = (self.clone(), user.clone());
        tokio::spawn(async move {
            let file = this.files.delete(id, &user).await?;
            remove(&file.path).await;
            this.websockets
                .broadcast(WebSocketMessage::FileDeleted(file))
                .await;
            Ok(())
        })
        .await?
    }
}

async fn write(path: &str, data: &[u8]) -> Result<()> {
    let mut file = fs::File::create_new(path).await?;
    file.write_all(data).await?;
    file.sync_all().await?;
    Ok(())
}

async fn remove(path: &str) {
    if let Err(e) = fs::remove_file(path).await {
        warn!("couldn't remove {path}: {e}");
    }
}
