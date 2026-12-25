use crate::error::Result;
use sqlx::{Connection, SqliteConnection, SqlitePool};
use tracing::{error, info};

pub struct MigrationManager {
    pool: SqlitePool,
}

impl MigrationManager {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn run_migrations(&self) -> Result<()> {
        info!("Starting database migrations");

        // A second connection opened partway through would go on using the old table layout.
        let mut connection = self.pool.acquire().await?;
        self.create_migrations_table(&mut connection).await?;

        let current_version = self.get_current_version(&mut connection).await?;
        info!("Current migration version: {}", current_version);

        let migrations = self.get_migrations();
        let mut applied_count = 0;

        for migration in migrations {
            if migration.version > current_version {
                info!(
                    "Applying migration {}: {}",
                    migration.version, migration.name
                );
                self.apply_migration(&mut connection, &migration).await?;
                applied_count += 1;
            }
        }

        if applied_count > 0 {
            info!("Applied {} migrations successfully", applied_count);
        } else {
            info!("No new migrations to apply");
        }

        Ok(())
    }

    async fn create_migrations_table(&self, connection: &mut SqliteConnection) -> Result<()> {
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS _migrations (
                version INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                applied_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
                checksum TEXT NOT NULL
            )
        "#,
        )
        .execute(connection)
        .await?;

        Ok(())
    }

    async fn get_current_version(&self, connection: &mut SqliteConnection) -> Result<i64> {
        let version: Option<i64> = sqlx::query_scalar("SELECT MAX(version) FROM _migrations")
            .fetch_one(connection)
            .await?;
        Ok(version.unwrap_or(0))
    }

    async fn apply_migration(
        &self,
        connection: &mut SqliteConnection,
        migration: &Migration,
    ) -> Result<()> {
        let mut tx = connection.begin().await?;

        for statement in migration.sql_statements {
            sqlx::query(*statement)
                .execute(&mut *tx)
                .await
                .inspect_err(|e| error!("Migration {} failed: {}", migration.version, e))?;
        }

        sqlx::query(
            r#"
            INSERT INTO _migrations (version, name, checksum)
            VALUES (?, ?, ?)
        "#,
        )
        .bind(migration.version)
        .bind(migration.name)
        .bind(migration.checksum)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }

    fn get_migrations(&self) -> Vec<Migration> {
        vec![
            Migration {
                version: 1,
                name: "create_items_table",
                checksum: "items_v1",
                sql_statements: &[
                    r#"
                    CREATE TABLE items (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        name TEXT NOT NULL,
                        description TEXT,
                        created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
                        updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
                        tags TEXT DEFAULT '[]',
                        metadata TEXT DEFAULT '{}',
                        created_by INTEGER,
                        FOREIGN KEY (created_by) REFERENCES users(id)
                    )
                    "#,
                    r#"
                    CREATE INDEX idx_items_name ON items(name)
                    "#,
                    r#"
                    CREATE INDEX idx_items_created_at ON items(created_at)
                    "#,
                    r#"
                    CREATE INDEX idx_items_updated_at ON items(updated_at)
                    "#,
                ],
            },
            Migration {
                version: 2,
                name: "create_users_table",
                checksum: "users_v1",
                sql_statements: &[
                    r#"
                    CREATE TABLE users (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        username TEXT NOT NULL UNIQUE,
                        email TEXT NOT NULL UNIQUE,
                        password_hash TEXT NOT NULL,
                        role TEXT NOT NULL DEFAULT 'User',
                        created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
                        last_login DATETIME,
                        is_active BOOLEAN NOT NULL DEFAULT 1
                    )
                    "#,
                    r#"
                    CREATE INDEX idx_users_username ON users(username)
                    "#,
                    r#"
                    CREATE INDEX idx_users_email ON users(email)
                    "#,
                ],
            },
            Migration {
                version: 3,
                name: "create_files_table",
                checksum: "files_v1",
                sql_statements: &[
                    r#"
                    CREATE TABLE files (
                        id TEXT PRIMARY KEY,
                        filename TEXT NOT NULL,
                        original_filename TEXT NOT NULL,
                        content_type TEXT NOT NULL,
                        size INTEGER NOT NULL,
                        path TEXT NOT NULL,
                        uploaded_by INTEGER NOT NULL,
                        created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
                        item_id INTEGER,
                        FOREIGN KEY (uploaded_by) REFERENCES users(id),
                        FOREIGN KEY (item_id) REFERENCES items(id) ON DELETE SET NULL
                    )
                    "#,
                    r#"
                    CREATE INDEX idx_files_item_id ON files(item_id)
                    "#,
                    r#"
                    CREATE INDEX idx_files_uploaded_by ON files(uploaded_by)
                    "#,
                ],
            },
            Migration {
                version: 4,
                name: "create_jobs_table",
                checksum: "jobs_v2",
                sql_statements: &[
                    r#"
                    CREATE TABLE jobs (
                        id TEXT PRIMARY KEY,
                        job_type TEXT NOT NULL,
                        status TEXT NOT NULL,
                        payload TEXT NOT NULL,
                        result TEXT,
                        error_message TEXT,
                        created_at TEXT NOT NULL,
                        started_at TEXT,
                        completed_at TEXT,
                        retry_count INTEGER NOT NULL DEFAULT 0,
                        max_retries INTEGER NOT NULL DEFAULT 3,
                        priority TEXT NOT NULL DEFAULT 'normal'
                    )
                    "#,
                    r#"
                    CREATE INDEX idx_jobs_status ON jobs(status)
                    "#,
                    r#"
                    CREATE INDEX idx_jobs_type ON jobs(job_type)
                    "#,
                    r#"
                    CREATE INDEX idx_jobs_created_at ON jobs(created_at)
                    "#,
                    r#"
                    CREATE INDEX idx_jobs_priority ON jobs(priority)
                    "#,
                ],
            },
            Migration {
                version: 5,
                name: "create_fts_search",
                checksum: "fts_v1",
                sql_statements: &[
                    r#"
                    CREATE VIRTUAL TABLE items_fts USING fts5(
                        name, 
                        description, 
                        content='items', 
                        content_rowid='id'
                    )
                    "#,
                    r#"
                    CREATE TRIGGER items_fts_insert AFTER INSERT ON items BEGIN
                        INSERT INTO items_fts(rowid, name, description) 
                        VALUES (new.id, new.name, new.description);
                    END
                    "#,
                    r#"
                    CREATE TRIGGER items_fts_delete AFTER DELETE ON items BEGIN
                        INSERT INTO items_fts(items_fts, rowid, name, description) 
                        VALUES('delete', old.id, old.name, old.description);
                    END
                    "#,
                    r#"
                    CREATE TRIGGER items_fts_update AFTER UPDATE ON items BEGIN
                        INSERT INTO items_fts(items_fts, rowid, name, description) 
                        VALUES('delete', old.id, old.name, old.description);
                        INSERT INTO items_fts(rowid, name, description) 
                        VALUES (new.id, new.name, new.description);
                    END
                    "#,
                ],
            },
            Migration {
                version: 6,
                name: "update_jobs_table",
                checksum: "jobs_update_v2",
                sql_statements: &[
                    r#"
                    -- Create new jobs table with all required columns
                    CREATE TABLE IF NOT EXISTS jobs_new (
                        id TEXT PRIMARY KEY,
                        job_type TEXT NOT NULL,
                        status TEXT NOT NULL,
                        payload TEXT NOT NULL,
                        result TEXT,
                        error_message TEXT,
                        created_at TEXT NOT NULL,
                        started_at TEXT,
                        completed_at TEXT,
                        retry_count INTEGER NOT NULL DEFAULT 0,
                        max_retries INTEGER NOT NULL DEFAULT 3,
                        priority TEXT NOT NULL DEFAULT 'normal'
                    )
                    "#,
                    r#"
                    -- Copy data from old table if it exists
                    INSERT OR IGNORE INTO jobs_new (id, job_type, status, payload, error_message, created_at, started_at, completed_at)
                    SELECT id, job_type, status, payload, 
                           COALESCE(error_message, '') as error_message,
                           created_at, started_at, completed_at
                    FROM jobs WHERE EXISTS (SELECT name FROM sqlite_master WHERE type='table' AND name='jobs')
                    "#,
                    r#"
                    -- Drop old table if it exists
                    DROP TABLE IF EXISTS jobs
                    "#,
                    r#"
                    -- Rename new table to jobs
                    ALTER TABLE jobs_new RENAME TO jobs
                    "#,
                    r#"
                    CREATE INDEX IF NOT EXISTS idx_jobs_status ON jobs(status)
                    "#,
                    r#"
                    CREATE INDEX IF NOT EXISTS idx_jobs_type ON jobs(job_type)
                    "#,
                    r#"
                    CREATE INDEX IF NOT EXISTS idx_jobs_created_at ON jobs(created_at)
                    "#,
                    r#"
                    CREATE INDEX IF NOT EXISTS idx_jobs_priority ON jobs(priority)
                    "#,
                ],
            },
            Migration {
                version: 7,
                name: "add_sessions_and_real_jobs",
                checksum: "sessions_jobs_v1",
                sql_statements: &[
                    // Tokens carry this number. Signing out adds one, which ends them all.
                    r#"
                    ALTER TABLE users ADD COLUMN session INTEGER NOT NULL DEFAULT 1
                    "#,
                    // Every job before this version was simulated, so no result in here is real.
                    r#"
                    DROP TABLE jobs
                    "#,
                    r#"
                    CREATE TABLE jobs (
                        id TEXT PRIMARY KEY,
                        request TEXT NOT NULL,
                        status TEXT NOT NULL,
                        last_id INTEGER NOT NULL DEFAULT 0,
                        items INTEGER NOT NULL DEFAULT 0,
                        bytes INTEGER NOT NULL DEFAULT 0,
                        error_message TEXT,
                        created_by INTEGER NOT NULL,
                        created_at TEXT NOT NULL,
                        started_at TEXT,
                        completed_at TEXT,
                        FOREIGN KEY (created_by) REFERENCES users(id)
                    )
                    "#,
                    r#"
                    CREATE INDEX idx_jobs_status ON jobs(status, created_at)
                    "#,
                ],
            },
        ]
    }
}

#[derive(Debug, Clone)]
struct Migration {
    version: i64,
    name: &'static str,
    checksum: &'static str,
    sql_statements: &'static [&'static str],
}

pub async fn run_migrations(pool: SqlitePool) -> Result<()> {
    let migration_manager = MigrationManager::new(pool);
    migration_manager.run_migrations().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::get_database_pool;

    async fn versions(pool: &SqlitePool) -> Vec<i64> {
        sqlx::query_scalar("SELECT version FROM _migrations ORDER BY version")
            .fetch_all(pool)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn a_new_database_gets_every_migration_once() {
        let folder = tempfile::tempdir().unwrap();
        let url = format!("sqlite:{}", folder.path().join("new.db").display());
        let pool = get_database_pool(&url).await.unwrap();

        run_migrations(pool.clone()).await.unwrap();
        run_migrations(pool.clone()).await.unwrap();
        assert_eq!(versions(&pool).await, [1, 2, 3, 4, 5, 6, 7]);
    }

    /// Rows as the version before migration 7 wrote them.
    #[tokio::test]
    async fn an_old_database_keeps_its_users_and_items() {
        let folder = tempfile::tempdir().unwrap();
        let url = format!("sqlite:{}", folder.path().join("old.db").display());
        let pool = get_database_pool(&url).await.unwrap();
        let manager = MigrationManager::new(pool.clone());
        let mut old = pool.acquire().await.unwrap();
        manager.create_migrations_table(&mut old).await.unwrap();
        for migration in manager.get_migrations().iter().filter(|m| m.version < 7) {
            manager.apply_migration(&mut old, migration).await.unwrap();
        }
        for row in [
            "INSERT INTO users (username, email, password_hash, role, created_at)
             VALUES ('sam', 'sam@example.com', 'x', 'user', '2026-10-26T18:43:11.055907853+00:00')",
            "INSERT INTO items (name, created_at, updated_at, tags, metadata)
             VALUES ('Lamp', '2026-10-26T18:43:11.055907853+00:00', '2026-10-26T18:43:11+00:00', '[\"a\"]', '{\"k\":1}')",
            "INSERT INTO jobs (id, job_type, status, payload, created_at)
             VALUES ('1', 'EmailNotification', 'Completed', '{}', '2026-10-26T18:43:11+00:00')",
        ] {
            sqlx::query(row).execute(&mut *old).await.unwrap();
        }
        drop(old);
        pool.close().await;

        let pool = get_database_pool(&url).await.unwrap();
        run_migrations(pool.clone()).await.unwrap();

        assert_eq!(versions(&pool).await, [1, 2, 3, 4, 5, 6, 7]);
        let user = crate::auth::UserRepository::new(pool.clone())
            .by_id(1)
            .await
            .unwrap()
            .unwrap();
        assert_eq!((user.username.as_str(), user.session), ("sam", 1));
        let item = crate::database::ItemRepository::new(pool.clone())
            .get(1)
            .await
            .unwrap();
        assert_eq!(
            (item.name.as_str(), item.tags.as_slice()),
            ("Lamp", ["a".to_string()].as_slice())
        );
        assert_eq!(
            item.created_at.unix_timestamp_nanos() % 1_000_000_000,
            55_907_853
        );
        let jobs: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(jobs, 0);
    }
}
