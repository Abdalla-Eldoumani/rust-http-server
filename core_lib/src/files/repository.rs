use super::models::{File, FileListQuery, FileListResponse};
use crate::auth::AuthUser;
use crate::error::{AppError, Result};
use sqlx::SqlitePool;
use uuid::Uuid;

/// Every read and write here is told who is asking. Somebody else's file looks the same as one
/// that doesn't exist, except to an admin.
#[derive(Clone)]
pub struct FileRepository {
    pool: SqlitePool,
}

impl FileRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// Checks the user's space in the same statement, so two uploads together can't go over it.
    /// Each file counts as 4 KB at least, because that's what it takes on the disk.
    pub async fn create(&self, file: &File, bytes_per_user: u64) -> Result<()> {
        let created = sqlx::query(
            "INSERT INTO files (id, filename, original_filename, content_type, size, path, uploaded_by, created_at, item_id)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9
             WHERE (SELECT coalesce(sum(max(size, 4096)), 0) FROM files WHERE uploaded_by = ?7) + max(?5, 4096) <= ?10",
        )
        .bind(&file.id)
        .bind(&file.filename)
        .bind(&file.original_filename)
        .bind(&file.content_type)
        .bind(file.size)
        .bind(&file.path)
        .bind(file.uploaded_by)
        .bind(file.created_at)
        .bind(file.item_id)
        .bind(i64::try_from(bytes_per_user).unwrap_or(i64::MAX))
        .execute(&self.pool)
        .await
        .map_err(no_such_item)?;
        if created.rows_affected() == 0 {
            let megabytes = bytes_per_user / 1024 / 1024;
            return Err(AppError::BadRequest(format!(
                "Your {megabytes} MB are full, delete a file first"
            )));
        }
        Ok(())
    }

    pub async fn get(&self, id: Uuid, user: &AuthUser) -> Result<File> {
        sqlx::query_as("SELECT * FROM files WHERE id = ? AND (uploaded_by = ? OR ?)")
            .bind(id.to_string())
            .bind(user.user_id)
            .bind(user.is_admin())
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| no_file(id))
    }

    pub async fn list(&self, query: &FileListQuery, user: &AuthUser) -> Result<FileListResponse> {
        let limit = query.limit.unwrap_or(50).clamp(1, 100);
        let offset = query.offset.unwrap_or(0);
        let files = sqlx::query_as(
            "SELECT * FROM files WHERE (uploaded_by = ?1 OR ?2) AND (?3 IS NULL OR item_id = ?3)
             ORDER BY rowid DESC LIMIT ?4 OFFSET ?5",
        )
        .bind(user.user_id)
        .bind(user.is_admin())
        .bind(query.item_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?;
        let total = sqlx::query_scalar(
            "SELECT count(*) FROM files WHERE (uploaded_by = ?1 OR ?2) AND (?3 IS NULL OR item_id = ?3)",
        )
        .bind(user.user_id)
        .bind(user.is_admin())
        .bind(query.item_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(FileListResponse {
            files,
            total,
            limit,
            offset,
        })
    }

    pub async fn attach(&self, id: Uuid, item_id: Option<i64>, user: &AuthUser) -> Result<File> {
        sqlx::query_as(
            "UPDATE files SET item_id = ? WHERE id = ? AND (uploaded_by = ? OR ?) RETURNING *",
        )
        .bind(item_id)
        .bind(id.to_string())
        .bind(user.user_id)
        .bind(user.is_admin())
        .fetch_optional(&self.pool)
        .await
        .map_err(no_such_item)?
        .ok_or_else(|| no_file(id))
    }

    pub async fn delete(&self, id: Uuid, user: &AuthUser) -> Result<File> {
        sqlx::query_as("DELETE FROM files WHERE id = ? AND (uploaded_by = ? OR ?) RETURNING *")
            .bind(id.to_string())
            .bind(user.user_id)
            .bind(user.is_admin())
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| no_file(id))
    }
}

fn no_file(id: Uuid) -> AppError {
    AppError::NotFound(format!("There's no file {id}"))
}

fn no_such_item(error: sqlx::Error) -> AppError {
    match error.as_database_error() {
        Some(e) if e.is_foreign_key_violation() => {
            AppError::BadRequest("There's no item with that id".into())
        }
        _ => error.into(),
    }
}
