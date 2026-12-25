//! Writes items as JSON, CSV or YAML, one page after another.

use crate::error::Result;
use crate::models::Item;
use serde::{Deserialize, Serialize};
use std::fmt::Write;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    #[default]
    Json,
    Csv,
    Yaml,
}

impl ExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Json => "json",
            ExportFormat::Csv => "csv",
            ExportFormat::Yaml => "yaml",
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            ExportFormat::Json => "application/json",
            ExportFormat::Csv => "text/csv; charset=utf-8",
            ExportFormat::Yaml => "application/yaml",
        }
    }

    pub fn start(self) -> &'static str {
        match self {
            ExportFormat::Json => "[",
            ExportFormat::Csv => "id,name,description,tags,created_at,updated_at\n",
            ExportFormat::Yaml => "",
        }
    }

    /// `first` is true for the page that follows `start`.
    pub fn page(self, items: &[Item], first: bool) -> Result<String> {
        let mut out = String::new();
        for (i, item) in items.iter().enumerate() {
            match self {
                ExportFormat::Json => {
                    out.push_str(if first && i == 0 { "\n" } else { ",\n" });
                    out.push_str(&serde_json::to_string(item)?);
                }
                ExportFormat::Csv => {
                    let row = [
                        item.id.to_string(),
                        csv_text(&item.name),
                        csv_text(item.description.as_deref().unwrap_or("")),
                        csv_text(&item.tags.join(";")),
                        date(item.created_at),
                        date(item.updated_at),
                    ];
                    out.push_str(&row.join(","));
                    out.push('\n');
                }
                ExportFormat::Yaml => out.push_str(&yaml_entry(item)?),
            }
        }
        Ok(out)
    }

    pub fn end(self, empty: bool) -> &'static str {
        match self {
            ExportFormat::Json => "\n]\n",
            ExportFormat::Yaml if empty => "[]\n",
            _ => "",
        }
    }
}

fn date(date: OffsetDateTime) -> String {
    date.format(&Rfc3339).unwrap_or_default()
}

/// A spreadsheet runs a cell that starts with one of these as a formula, and names come from strangers.
fn csv_text(value: &str) -> String {
    let quote = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        "'"
    } else {
        ""
    };
    format!("\"{}{}\"", quote, value.replace('"', "\"\""))
}

/// YAML reads any JSON value as itself, so only the outer list and the keys are written its way.
/// The one difference is a few characters that JSON allows raw and YAML doesn't.
fn yaml_entry(item: &Item) -> Result<String> {
    let fields = [
        ("- id", serde_json::to_string(&item.id)?),
        ("  name", serde_json::to_string(&item.name)?),
        ("  description", serde_json::to_string(&item.description)?),
        ("  tags", serde_json::to_string(&item.tags)?),
        ("  metadata", serde_json::to_string(&item.metadata)?),
        (
            "  created_at",
            serde_json::to_string(&date(item.created_at))?,
        ),
        (
            "  updated_at",
            serde_json::to_string(&date(item.updated_at))?,
        ),
    ];
    let mut entry = String::new();
    for (key, json) in fields {
        let _ = write!(entry, "{key}: ");
        for c in json.chars() {
            match c {
                '\u{7f}'..='\u{9f}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{feff}'
                | '\u{fffe}'
                | '\u{ffff}' => {
                    let _ = write!(entry, "\\u{:04x}", c as u32);
                }
                c => entry.push(c),
            }
        }
        entry.push('\n');
    }
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str) -> Item {
        Item {
            id: 1,
            name: name.into(),
            description: None,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
            tags: vec!["a".into(), "b".into()],
            metadata: serde_json::json!({ "k": 1 }),
        }
    }

    #[test]
    fn a_csv_name_stays_in_its_column_and_is_never_a_formula() {
        let row = |name| ExportFormat::Csv.page(&[item(name)], true).unwrap();
        assert_eq!(
            row("Cable, 2 m \"USB-C\""),
            "1,\"Cable, 2 m \"\"USB-C\"\"\",\"\",\"a;b\",1970-01-01T00:00:00Z,1970-01-01T00:00:00Z\n"
        );
        for formula in ["=1+1", "+1", "-1", "@SUM(A1)", "\t=1"] {
            assert!(
                row(formula).starts_with(&format!("1,\"'{formula}\"")),
                "{formula}"
            );
        }
    }

    #[test]
    fn json_is_one_array_however_many_pages_there_are() {
        let json = ExportFormat::Json;
        let whole = |pages: &[&[Item]]| {
            let mut out = json.start().to_string();
            for (i, page) in pages.iter().enumerate() {
                out += &json.page(page, i == 0).unwrap();
            }
            out += json.end(pages.is_empty());
            serde_json::from_str::<Vec<serde_json::Value>>(&out)
                .unwrap()
                .len()
        };
        assert_eq!(whole(&[]), 0);
        assert_eq!(whole(&[&[item("a"), item("b")], &[item("c")]]), 3);
    }

    #[test]
    fn yaml_escapes_what_a_yaml_reader_would_refuse() {
        let entry = ExportFormat::Yaml
            .page(&[item("tab\t: \u{7f}\u{2028}é")], true)
            .unwrap();
        assert!(
            entry.contains(r#"  name: "tab\t: \u007f\u2028é""#),
            "{entry}"
        );
        assert!(entry.starts_with("- id: 1\n  name: "), "{entry}");
    }
}
