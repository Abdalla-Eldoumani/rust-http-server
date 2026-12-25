use super::models::{Job, JobRequest};
use super::queue::{remove_if_there, JobQueue};
use crate::error::Result;
use crate::websocket::WebSocketMessage;
use std::io::SeekFrom;
use std::time::Duration;
use tokio::fs::OpenOptions;
use tokio::io::{AsyncSeekExt, AsyncWriteExt};
use tracing::{error, info};

const ITEMS_PER_PAGE: u32 = 500;

pub struct JobWorker {
    queue: JobQueue,
}

impl JobWorker {
    pub fn new(queue: JobQueue) -> Self {
        Self { queue }
    }

    pub async fn run(self) {
        loop {
            match self.queue.jobs.claim().await {
                Ok(Some(job)) => {
                    // Two jobs can arrive on one wake-up, so pass it on before starting.
                    self.queue.waiting.notify_one();
                    if let Err(e) = self.process_job(job).await {
                        error!("couldn't save the end of a job: {e}");
                    }
                }
                Ok(None) => self.queue.waiting.notified().await,
                Err(e) => {
                    error!("couldn't look for jobs: {e}");
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            }
        }
    }

    async fn process_job(&self, job: Job) -> Result<()> {
        let queue = &self.queue;
        let id = job.id.clone();
        info!(job = %id, items = job.items, "job started");
        queue
            .websockets
            .broadcast(WebSocketMessage::JobStarted(job.clone()))
            .await;

        // A task of its own, so a panic in an export fails the job and leaves the worker standing.
        let export = tokio::spawn(export_items(queue.clone(), job)).await;
        match export.map_err(Into::into).and_then(|export| export) {
            Ok(Some(job)) => {
                info!(job = %id, items = job.items, bytes = job.bytes, "job completed");
                queue
                    .websockets
                    .broadcast(WebSocketMessage::JobCompleted(job))
                    .await;
            }
            Ok(None) => info!(job = %id, "job cancelled"),
            Err(e) => {
                error!(job = %id, "job failed: {e}");
                if let Some(job) = queue.jobs.fail(&id, &e.to_string()).await? {
                    remove_if_there(&queue.part(&job)).await;
                    queue
                        .websockets
                        .broadcast(WebSocketMessage::JobFailed(job))
                        .await;
                }
            }
        }
        Ok(())
    }
}

/// Writes the items a page after another. Each page is on the disk before the table says so, and
/// a restart cuts the file back to what the table says and continues from there. Returns nothing
/// when the job was cancelled.
async fn export_items(queue: JobQueue, mut job: Job) -> Result<Option<Job>> {
    let JobRequest::BulkExport { format } = job.request;
    let part = queue.part(&job);
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&part)
        .await?;

    if file.metadata().await?.len() < job.bytes as u64 {
        // The disk has less than the table promised, so none of it can be trusted.
        (job.last_id, job.items, job.bytes) = (0, 0, 0);
    }
    file.set_len(job.bytes as u64).await?;
    file.seek(SeekFrom::End(0)).await?;
    if job.bytes == 0 {
        file.write_all(format.start().as_bytes()).await?;
        job.bytes = format.start().len() as i64;
    }

    loop {
        let items = queue.items.after(job.last_id, ITEMS_PER_PAGE).await?;
        let Some(last) = items.last() else { break };
        let page = format.page(&items, job.items == 0)?;
        file.write_all(page.as_bytes()).await?;
        file.sync_data().await?;

        job.last_id = last.id;
        job.items += items.len() as i64;
        job.bytes += page.len() as i64;
        if !queue.jobs.save_progress(&job).await? {
            remove_if_there(&part).await;
            return Ok(None);
        }
    }

    let end = format.end(job.items == 0);
    file.write_all(end.as_bytes()).await?;
    file.sync_all().await?;
    job.bytes += end.len() as i64;

    let finished = queue.file(&job);
    tokio::fs::rename(&part, &finished).await?;
    let completed = queue.jobs.complete(&job).await?;
    if completed.is_none() {
        remove_if_there(&finished).await;
    }
    Ok(completed)
}
