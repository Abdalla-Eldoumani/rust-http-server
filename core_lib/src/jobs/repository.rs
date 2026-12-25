use super::models::{Job, JobCounts, JobListQuery, JobListResponse, JobRequest, JobStatus};
use crate::error::{AppError, Result};
use sqlx::{types::Json, SqlitePool};
use time::OffsetDateTime;
use uuid::Uuid;

/// The table is the queue.
#[derive(Clone)]
pub struct JobRepository {
    pool: SqlitePool,
}

impl JobRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn create(&self, request: &JobRequest, created_by: i64) -> Result<Job> {
        sqlx::query_as(
            "INSERT INTO jobs (id, request, status, created_by, created_at) VALUES (?, ?, ?, ?, ?) RETURNING *",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(Json(request))
        .bind(JobStatus::Pending)
        .bind(created_by)
        .bind(OffsetDateTime::now_utc())
        .fetch_one(&self.pool)
        .await
        .map_err(Into::into)
    }

    pub async fn get(&self, id: Uuid) -> Result<Job> {
        sqlx::query_as("SELECT * FROM jobs WHERE id = ?")
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("There's no job {id}")))
    }

    pub async fn list(&self, query: &JobListQuery) -> Result<JobListResponse> {
        let limit = query.limit.unwrap_or(50).clamp(1, 100);
        let offset = query.offset.unwrap_or(0);
        let jobs = sqlx::query_as(
            "SELECT * FROM jobs WHERE ?1 IS NULL OR status = ?1 ORDER BY rowid DESC LIMIT ?2 OFFSET ?3",
        )
        .bind(query.status)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?;
        let total = sqlx::query_scalar("SELECT count(*) FROM jobs WHERE ?1 IS NULL OR status = ?1")
            .bind(query.status)
            .fetch_one(&self.pool)
            .await?;
        Ok(JobListResponse {
            jobs,
            total,
            limit,
            offset,
        })
    }

    pub async fn counts(&self) -> Result<JobCounts> {
        let counts = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE status = 'Pending') AS pending_jobs,
                    count(*) FILTER (WHERE status = 'Running') AS running_jobs,
                    count(*) FILTER (WHERE status = 'Completed') AS completed_jobs,
                    count(*) FILTER (WHERE status = 'Failed') AS failed_jobs,
                    count(*) FILTER (WHERE status = 'Cancelled') AS cancelled_jobs
             FROM jobs",
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(counts)
    }

    /// Hands the oldest waiting job to one worker. It's a single statement, so two can't get the same one.
    pub async fn claim(&self) -> Result<Option<Job>> {
        let claimed = sqlx::query_as(
            "UPDATE jobs SET status = 'Running', started_at = coalesce(started_at, ?)
             WHERE id = (SELECT id FROM jobs WHERE status = 'Pending' ORDER BY rowid LIMIT 1)
             RETURNING *",
        )
        .bind(OffsetDateTime::now_utc())
        .fetch_optional(&self.pool)
        .await?;
        Ok(claimed)
    }

    /// False when the job isn't running any more, because somebody cancelled it.
    pub async fn save_progress(&self, job: &Job) -> Result<bool> {
        let saved = sqlx::query(
            "UPDATE jobs SET last_id = ?, items = ?, bytes = ? WHERE id = ? AND status = 'Running'",
        )
        .bind(job.last_id)
        .bind(job.items)
        .bind(job.bytes)
        .bind(&job.id)
        .execute(&self.pool)
        .await?;
        Ok(saved.rows_affected() == 1)
    }

    pub async fn complete(&self, job: &Job) -> Result<Option<Job>> {
        let completed = sqlx::query_as(
            "UPDATE jobs SET status = 'Completed', items = ?, bytes = ?, completed_at = ?
             WHERE id = ? AND status = 'Running'
             RETURNING *",
        )
        .bind(job.items)
        .bind(job.bytes)
        .bind(OffsetDateTime::now_utc())
        .bind(&job.id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(completed)
    }

    pub async fn fail(&self, id: &str, error: &str) -> Result<Option<Job>> {
        let failed = sqlx::query_as(
            "UPDATE jobs SET status = 'Failed', error_message = ?, completed_at = ?
             WHERE id = ? AND status = 'Running'
             RETURNING *",
        )
        .bind(error)
        .bind(OffsetDateTime::now_utc())
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(failed)
    }

    pub async fn cancel(&self, id: Uuid) -> Result<Option<Job>> {
        let cancelled = sqlx::query_as(
            "UPDATE jobs SET status = 'Cancelled', completed_at = ?
             WHERE id = ? AND status IN ('Pending', 'Running')
             RETURNING *",
        )
        .bind(OffsetDateTime::now_utc())
        .bind(id.to_string())
        .fetch_optional(&self.pool)
        .await?;
        Ok(cancelled)
    }

    /// For the start of the server. Nothing is running yet, so whatever says so was cut off.
    pub async fn requeue_interrupted(&self) -> Result<u64> {
        let interrupted =
            sqlx::query("UPDATE jobs SET status = 'Pending' WHERE status = 'Running'")
                .execute(&self.pool)
                .await?;
        Ok(interrupted.rows_affected())
    }

    pub async fn delete_finished_before(&self, date: OffsetDateTime) -> Result<Vec<Job>> {
        let deleted = sqlx::query_as(
            "DELETE FROM jobs WHERE julianday(completed_at) < julianday(?) RETURNING *",
        )
        .bind(date)
        .fetch_all(&self.pool)
        .await?;
        Ok(deleted)
    }
}
