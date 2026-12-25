use crate::error::{AppError, Result};
use crate::models::{Item, ItemChanges};
use sqlx::{types::Json, SqlitePool};
use time::OffsetDateTime;

#[derive(Clone)]
pub struct ItemRepository {
    pool: SqlitePool,
}

impl ItemRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn create(&self, item: ItemChanges, created_by: i64) -> Result<Item> {
        let now = OffsetDateTime::now_utc();
        sqlx::query_as(
            "INSERT INTO items (name, description, tags, metadata, created_at, updated_at, created_by)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             RETURNING *",
        )
        .bind(item.name)
        .bind(item.description.flatten())
        .bind(item.tags.map(Json))
        .bind(Json(item.metadata.flatten().unwrap_or_default()))
        .bind(now)
        .bind(now)
        .bind(created_by)
        .fetch_one(&self.pool)
        .await
        .map_err(Into::into)
    }

    pub async fn get(&self, id: i64) -> Result<Item> {
        sqlx::query_as("SELECT * FROM items WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| no_item(id))
    }

    pub async fn update(&self, id: i64, changes: ItemChanges) -> Result<Item> {
        sqlx::query_as(
            "UPDATE items
             SET name = coalesce(?, name),
                 description = CASE WHEN ? THEN ? ELSE description END,
                 tags = coalesce(?, tags),
                 metadata = coalesce(?, metadata),
                 updated_at = ?
             WHERE id = ?
             RETURNING *",
        )
        .bind(changes.name)
        .bind(changes.description.is_some())
        .bind(changes.description.flatten())
        .bind(changes.tags.map(Json))
        .bind(
            changes
                .metadata
                .map(|metadata| Json(metadata.unwrap_or_default())),
        )
        .bind(OffsetDateTime::now_utc())
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| no_item(id))
    }

    pub async fn delete(&self, id: i64) -> Result<()> {
        let deleted = sqlx::query("DELETE FROM items WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        if deleted.rows_affected() == 0 {
            return Err(no_item(id));
        }
        Ok(())
    }

    /// Newest first. Ids only go up, so they are the order the items were made in.
    pub async fn list(&self, limit: u32, offset: i64) -> Result<Vec<Item>> {
        let items = sqlx::query_as("SELECT * FROM items ORDER BY id DESC LIMIT ? OFFSET ?")
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?;
        Ok(items)
    }

    /// The next items after `id`, oldest first. An export reads the table this way so that an
    /// item added or deleted meanwhile can't shift the pages.
    pub async fn after(&self, id: i64, limit: u32) -> Result<Vec<Item>> {
        let items = sqlx::query_as("SELECT * FROM items WHERE id > ? ORDER BY id LIMIT ?")
            .bind(id)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?;
        Ok(items)
    }

    pub async fn count(&self) -> Result<i64> {
        Ok(sqlx::query_scalar("SELECT count(*) FROM items")
            .fetch_one(&self.pool)
            .await?)
    }
}

fn no_item(id: i64) -> AppError {
    AppError::NotFound(format!("There's no item {id}"))
}
