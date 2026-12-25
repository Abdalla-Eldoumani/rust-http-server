use crate::export::ExportFormat;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// What a job is asked to do. The body of `POST /api/jobs` and the stored row are both this.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "job_type", content = "payload")]
pub enum JobRequest {
    BulkExport {
        #[serde(default)]
        format: ExportFormat,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
pub enum JobStatus {
    #[serde(alias = "pending")]
    Pending,
    #[serde(alias = "running")]
    Running,
    #[serde(alias = "completed")]
    Completed,
    #[serde(alias = "failed")]
    Failed,
    #[serde(alias = "cancelled")]
    Cancelled,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Job {
    pub id: String,
    #[sqlx(json)]
    #[serde(flatten)]
    pub request: JobRequest,
    pub status: JobStatus,
    /// How far the export has got: the last item in the file, how many there are, and its length.
    #[serde(skip)]
    pub last_id: i64,
    pub items: i64,
    pub bytes: i64,
    pub error_message: Option<String>,
    pub created_by: i64,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub started_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub completed_at: Option<OffsetDateTime>,
}

impl Job {
    /// The name the finished file has on disk and in the download.
    pub fn file_name(&self) -> String {
        let JobRequest::BulkExport { format } = self.request;
        format!("items-{}.{}", self.id, format.extension())
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobListQuery {
    pub status: Option<JobStatus>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct JobListResponse {
    pub jobs: Vec<Job>,
    pub total: i64,
    pub limit: u32,
    pub offset: u32,
}

#[derive(Debug, Default, Serialize, sqlx::FromRow)]
pub struct JobCounts {
    pub pending_jobs: i64,
    pub running_jobs: i64,
    pub completed_jobs: i64,
    pub failed_jobs: i64,
    pub cancelled_jobs: i64,
}
