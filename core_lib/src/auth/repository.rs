use crate::auth::models::{User, UserRole};
use crate::error::{AppError, Result};
use sqlx::SqlitePool;
use time::OffsetDateTime;

#[derive(Clone)]
pub struct UserRepository {
    pool: SqlitePool,
}

impl UserRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// Names and addresses are compared without case, so nobody can register "Admin" beside "admin".
    pub async fn create(&self, username: &str, email: &str, password_hash: &str) -> Result<User> {
        sqlx::query_as(
            "INSERT INTO users (username, email, password_hash, role, created_at)
             SELECT ?1, ?2, ?3, ?4, ?5
             WHERE NOT EXISTS (
                 SELECT 1 FROM users WHERE username = ?1 COLLATE NOCASE OR email = ?2 COLLATE NOCASE
             )
             RETURNING *",
        )
        .bind(username)
        .bind(email)
        .bind(password_hash)
        .bind(UserRole::User)
        .bind(OffsetDateTime::now_utc())
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| AppError::BadRequest("That username or email is already taken".into()))
    }

    pub async fn by_id(&self, id: i64) -> Result<Option<User>> {
        Ok(sqlx::query_as("SELECT * FROM users WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?)
    }

    /// A username can't have an @ in it, so the two can't be mixed up.
    pub async fn by_username_or_email(&self, name: &str) -> Result<Option<User>> {
        let user = sqlx::query_as(
            "SELECT * FROM users WHERE username = ?1 COLLATE NOCASE OR email = ?1 COLLATE NOCASE",
        )
        .bind(name)
        .fetch_optional(&self.pool)
        .await?;
        Ok(user)
    }

    pub async fn record_login(&self, id: i64) -> Result<()> {
        sqlx::query("UPDATE users SET last_login = ? WHERE id = ?")
            .bind(OffsetDateTime::now_utc())
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Ends every token the user has.
    pub async fn end_sessions(&self, id: i64) -> Result<()> {
        sqlx::query("UPDATE users SET session = session + 1 WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn make_admin(&self, username: &str) -> Result<()> {
        let changed = sqlx::query("UPDATE users SET role = ? WHERE username = ? COLLATE NOCASE")
            .bind(UserRole::Admin)
            .bind(username)
            .execute(&self.pool)
            .await?;
        if changed.rows_affected() == 0 {
            return Err(AppError::NotFound(format!(
                "There's no user called {username}"
            )));
        }
        Ok(())
    }
}
