use sqlx::{FromRow, QueryBuilder, Row, Sqlite, SqlitePool};

use crate::error::{AppError, Result};
use crate::models::Item;
use crate::search::{SearchQuery, SearchResult, SearchResultItem, SortField, SortOrder};
use crate::validation::check_text;

const MAX_TEXT: usize = 500;
const MAX_TAGS: usize = 20;

#[derive(Clone)]
pub struct SearchEngine {
    pool: SqlitePool,
}

impl SearchEngine {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn search(&self, query: &SearchQuery) -> Result<SearchResult> {
        let words = query.q.as_deref().map(match_expression).unwrap_or_default();
        let has_text = !words.is_empty();
        check(query, has_text)?;

        let limit = query.limit.unwrap_or(50).clamp(1, 100);
        let offset = query.offset.unwrap_or(0);

        let mut find = QueryBuilder::new("SELECT i.*");
        if has_text {
            // FTS5 ranks are negative with the best match lowest. highlight changes a column only where it matched.
            find.push(", -items_fts.rank AS relevance");
            find.push(", highlight(items_fts, 0, char(1), '') <> i.name AS in_name");
            find.push(", coalesce(highlight(items_fts, 1, char(1), '') <> i.description, 0) AS in_description");
        }
        push_matching(&mut find, query, &words);
        find.push(" ORDER BY ")
            .push(order_by(query, has_text))
            .push(", i.id");
        find.push(" LIMIT ")
            .push_bind(limit)
            .push(" OFFSET ")
            .push_bind(offset);

        let mut count = QueryBuilder::new("SELECT count(*)");
        push_matching(&mut count, query, &words);

        let rows = find.build().fetch_all(&self.pool).await?;
        let total_count: i64 = count.build_query_scalar().fetch_one(&self.pool).await?;

        let mut items = Vec::with_capacity(rows.len());
        for row in &rows {
            let mut matched_fields = Vec::new();
            let mut relevance_score = None;
            if has_text {
                relevance_score = Some(row.try_get("relevance")?);
                if row.try_get("in_name")? {
                    matched_fields.push("name");
                }
                if row.try_get("in_description")? {
                    matched_fields.push("description");
                }
            }
            let item = Item::from_row(row)?;
            items.push(SearchResultItem {
                item,
                matched_fields,
                relevance_score,
            });
        }

        let has_more = i64::from(offset) + (items.len() as i64) < total_count;
        Ok(SearchResult {
            items,
            total_count,
            limit,
            offset,
            has_more,
        })
    }
}

fn check(query: &SearchQuery, has_text: bool) -> Result<()> {
    check_text("q", query.q.as_deref().unwrap_or(""), 0..=MAX_TEXT)?;
    if tags(query).count() > MAX_TAGS {
        return Err(AppError::BadRequest(format!(
            "At most {MAX_TAGS} tags in one search"
        )));
    }
    let wants_relevance =
        query.min_relevance.is_some() || query.sort_by == Some(SortField::Relevance);
    if wants_relevance && !has_text {
        return Err(AppError::BadRequest(
            "Relevance needs something to search for: add q".into(),
        ));
    }
    Ok(())
}

/// Each word is quoted, because FTS5 reads the - in wi-fi and the + in C++ as operators.
fn match_expression(text: &str) -> String {
    text.split_whitespace()
        .map(|word| format!("\"{}\"", word.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" ")
}

fn tags(query: &SearchQuery) -> impl Iterator<Item = &str> {
    query
        .tags
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
}

fn push_matching(sql: &mut QueryBuilder<Sqlite>, query: &SearchQuery, words: &str) {
    if words.is_empty() {
        sql.push(" FROM items i WHERE 1 = 1");
    } else {
        sql.push(" FROM items_fts JOIN items i ON i.id = items_fts.rowid WHERE items_fts MATCH ");
        sql.push_bind(words.to_string());
        if let Some(least) = query.min_relevance {
            sql.push(" AND -items_fts.rank >= ").push_bind(least);
        }
    }

    if tags(query).next().is_some() {
        sql.push(" AND EXISTS (SELECT 1 FROM json_each(i.tags) WHERE value IN (");
        let mut list = sql.separated(", ");
        for tag in tags(query) {
            list.push_bind(tag.to_string());
        }
        sql.push("))");
    }

    for (column, bound) in [
        ("i.created_at) >= ", query.created_after),
        ("i.created_at) <= ", query.created_before),
        ("i.updated_at) >= ", query.updated_after),
        ("i.updated_at) <= ", query.updated_before),
    ] {
        // As text, 12:00+02:00 would sort after 11:00Z.
        if let Some(time) = bound {
            sql.push(" AND julianday(")
                .push(column)
                .push("julianday(")
                .push_bind(time)
                .push(")");
        }
    }
}

fn order_by(query: &SearchQuery, has_text: bool) -> &'static str {
    let default = if has_text {
        SortField::Relevance
    } else {
        SortField::CreatedAt
    };
    let ascending = query.sort_order == Some(SortOrder::Asc);
    match (query.sort_by.unwrap_or(default), ascending) {
        (SortField::Name, true) => "i.name COLLATE NOCASE ASC",
        (SortField::Name, false) => "i.name COLLATE NOCASE DESC",
        (SortField::CreatedAt, true) => "i.id ASC",
        (SortField::CreatedAt, false) => "i.id DESC",
        (SortField::UpdatedAt, true) => "i.updated_at ASC",
        (SortField::UpdatedAt, false) => "i.updated_at DESC",
        (SortField::Relevance, true) => "relevance ASC",
        (SortField::Relevance, false) => "relevance DESC",
    }
}
