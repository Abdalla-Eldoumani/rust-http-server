use super::models::{Job, JobCounts, JobListQuery, JobListResponse, JobRequest};
use super::repository::JobRepository;
use super::worker::JobWorker;
use crate::database::ItemRepository;
use crate::error::Result;
use crate::websocket::{WebSocketManager, WebSocketMessage};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use time::{Duration, OffsetDateTime};
use tokio::sync::Notify;
use tracing::{info, warn};
use uuid::Uuid;

#[derive(Clone)]
pub struct JobQueue {
    pub(super) jobs: JobRepository,
    pub(super) items: ItemRepository,
    pub(super) websockets: WebSocketManager,
    pub(super) directory: Arc<Path>,
    pub(super) waiting: Arc<Notify>,
}

impl JobQueue {
    pub fn new(
        jobs: JobRepository,
        items: ItemRepository,
        websockets: WebSocketManager,
        directory: &Path,
    ) -> Self {
        Self {
            jobs,
            items,
            websockets,
            directory: directory.into(),
            waiting: Arc::default(),
        }
    }

    pub async fn start_workers(&self, worker_count: usize) -> Result<()> {
        let interrupted = self.jobs.requeue_interrupted().await?;
        if interrupted > 0 {
            info!("{interrupted} jobs were cut off by the last shutdown and will carry on");
        }
        for _ in 0..worker_count {
            tokio::spawn(JobWorker::new(self.clone()).run());
        }
        Ok(())
    }

    pub async fn submit_job(&self, request: &JobRequest, created_by: i64) -> Result<Job> {
        let job = self.jobs.create(request, created_by).await?;
        self.waiting.notify_one();
        Ok(job)
    }

    pub async fn get_job(&self, id: Uuid) -> Result<Job> {
        self.jobs.get(id).await
    }

    pub async fn list_jobs(&self, query: &JobListQuery) -> Result<JobListResponse> {
        self.jobs.list(query).await
    }

    pub async fn counts(&self) -> Result<JobCounts> {
        self.jobs.counts().await
    }

    /// Returns nothing when the job had already finished. A running one stops after its current page.
    pub async fn cancel_job(&self, id: Uuid) -> Result<Option<Job>> {
        let cancelled = self.jobs.cancel(id).await?;
        if let Some(job) = &cancelled {
            self.websockets
                .broadcast(WebSocketMessage::JobCancelled(job.clone()))
                .await;
        }
        Ok(cancelled)
    }

    pub async fn cleanup_old_jobs(&self, days: i64) -> Result<usize> {
        let deleted = self
            .jobs
            .delete_finished_before(OffsetDateTime::now_utc() - Duration::days(days))
            .await?;
        for job in &deleted {
            remove_if_there(&self.file(job)).await;
        }
        Ok(deleted.len())
    }

    pub fn file(&self, job: &Job) -> PathBuf {
        self.directory.join(job.file_name())
    }

    /// Where the file grows until it is complete.
    pub(super) fn part(&self, job: &Job) -> PathBuf {
        self.directory.join(format!("{}.part", job.id))
    }
}

pub(super) async fn remove_if_there(path: &Path) {
    if let Err(e) = tokio::fs::remove_file(path).await {
        if e.kind() != std::io::ErrorKind::NotFound {
            warn!("couldn't remove {}: {e}", path.display());
        }
    }
}
