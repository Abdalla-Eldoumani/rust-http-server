use crate::cache::CacheManager;
use crate::database::ItemRepository;
use crate::error::Result;
use crate::models::{Item, ItemChanges, NewItem};
use crate::websocket::{WebSocketManager, WebSocketMessage};
use std::future::Future;

/// Every item write goes through here, so none of them can leave an old answer in the cache or
/// go unannounced.
#[derive(Clone)]
pub struct ItemService {
    items: ItemRepository,
    cache: CacheManager,
    websockets: WebSocketManager,
}

impl ItemService {
    pub fn new(items: ItemRepository, cache: CacheManager, websockets: WebSocketManager) -> Self {
        Self {
            items,
            cache,
            websockets,
        }
    }

    pub async fn list(&self, limit: u32, offset: i64) -> Result<Vec<Item>> {
        self.items.list(limit, offset).await
    }

    pub async fn after(&self, id: i64, limit: u32) -> Result<Vec<Item>> {
        self.items.after(id, limit).await
    }

    pub async fn get(&self, id: i64) -> Result<Item> {
        self.items.get(id).await
    }

    pub async fn count(&self) -> Result<i64> {
        self.items.count().await
    }

    pub async fn create(&self, item: NewItem, created_by: i64) -> Result<Item> {
        let item = ItemChanges::from(item);
        item.check()?;
        let items = self.items.clone();
        self.write(
            async move { items.create(item, created_by).await },
            |item| WebSocketMessage::ItemCreated(item.clone()),
        )
        .await
    }

    pub async fn update(&self, id: i64, changes: ItemChanges) -> Result<Item> {
        changes.check()?;
        let items = self.items.clone();
        self.write(async move { items.update(id, changes).await }, |item| {
            WebSocketMessage::ItemUpdated(item.clone())
        })
        .await
    }

    pub async fn delete(&self, id: i64) -> Result<()> {
        let items = self.items.clone();
        self.write(async move { items.delete(id).await }, move |_| {
            WebSocketMessage::ItemDeleted { id }
        })
        .await
    }

    /// A task of its own, because a client that hangs up drops the handler: the write would still
    /// be saved, with nothing left to clear the cache.
    async fn write<T: Send + 'static>(
        &self,
        write: impl Future<Output = Result<T>> + Send + 'static,
        message: impl FnOnce(&T) -> WebSocketMessage + Send + 'static,
    ) -> Result<T> {
        let Self {
            cache, websockets, ..
        } = self.clone();
        tokio::spawn(async move {
            let written = write.await?;
            cache.clear();
            websockets.broadcast(message(&written)).await;
            Ok(written)
        })
        .await?
    }
}
