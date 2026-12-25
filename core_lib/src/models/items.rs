use crate::error::{AppError, Result};
use crate::validation::check_text;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use time::OffsetDateTime;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Item {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    #[sqlx(json)]
    pub tags: Vec<String>,
    #[sqlx(json)]
    pub metadata: Value,
}

/// The body of POST and PUT. A field that isn't listed here is ignored, so a client can't set
/// an id or an owner.
#[derive(Debug, Clone, Deserialize)]
pub struct NewItem {
    pub name: String,
    pub description: Option<String>,
    pub tags: Option<Vec<String>>,
    pub metadata: Option<Map<String, Value>>,
}

/// The body of PATCH. A field that is missing keeps its value.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ItemChanges {
    pub name: Option<String>,
    #[serde(deserialize_with = "present")]
    pub description: Option<Option<String>>,
    pub tags: Option<Vec<String>>,
    #[serde(deserialize_with = "present")]
    pub metadata: Option<Option<Map<String, Value>>>,
}

/// Tells `null`, which clears the field, from a field that was left out.
fn present<'de, T, D>(value: D) -> std::result::Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::deserialize(value).map(Some)
}

impl From<NewItem> for ItemChanges {
    fn from(item: NewItem) -> Self {
        Self {
            name: Some(item.name),
            description: Some(item.description),
            tags: Some(item.tags.unwrap_or_default()),
            metadata: Some(item.metadata),
        }
    }
}

impl ItemChanges {
    pub fn check(&self) -> Result<()> {
        if *self == Self::default() {
            return Err(AppError::BadRequest("There's nothing to change".into()));
        }
        if let Some(name) = &self.name {
            check_text("name", name, 1..=255)?;
        }
        if let Some(Some(description)) = &self.description {
            check_text("description", description, 0..=2000)?;
        }
        if let Some(tags) = &self.tags {
            if tags.len() > 50 {
                return Err(AppError::BadRequest(
                    "An item can have 50 tags at most".into(),
                ));
            }
            for tag in tags {
                check_text("A tag", tag, 1..=50)?;
            }
        }
        if let Some(Some(metadata)) = &self.metadata {
            if serde_json::to_string(metadata)?.len() > 10_000 {
                return Err(AppError::BadRequest(
                    "metadata is limited to 10,000 bytes".into(),
                ));
            }
        }
        Ok(())
    }
}
