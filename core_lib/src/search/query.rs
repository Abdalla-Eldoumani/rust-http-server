use crate::models::Item;
use serde::{Deserialize, Serialize};
use time::{serde::rfc3339, OffsetDateTime};

/// The query string of `GET /api/items/search`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchQuery {
    pub q: Option<String>,
    /// Comma-separated. An item matches when it has any of them.
    pub tags: Option<String>,
    #[serde(default, with = "rfc3339::option")]
    pub created_after: Option<OffsetDateTime>,
    #[serde(default, with = "rfc3339::option")]
    pub created_before: Option<OffsetDateTime>,
    #[serde(default, with = "rfc3339::option")]
    pub updated_after: Option<OffsetDateTime>,
    #[serde(default, with = "rfc3339::option")]
    pub updated_before: Option<OffsetDateTime>,
    pub min_relevance: Option<f64>,
    pub sort_by: Option<SortField>,
    pub sort_order: Option<SortOrder>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortField {
    Name,
    CreatedAt,
    UpdatedAt,
    Relevance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortOrder {
    Asc,
    Desc,
}

#[derive(Debug, Serialize)]
pub struct SearchResult {
    pub items: Vec<SearchResultItem>,
    pub total_count: i64,
    pub limit: u32,
    pub offset: u32,
    pub has_more: bool,
}

#[derive(Debug, Serialize)]
pub struct SearchResultItem {
    pub item: Item,
    pub matched_fields: Vec<&'static str>,
    /// Higher is a better match. Null when there was no search text.
    pub relevance_score: Option<f64>,
}
