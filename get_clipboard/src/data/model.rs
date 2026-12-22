use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use time::OffsetDateTime;
use time::serde::timestamp;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntryMetadata {
    pub hash: String,
    pub kind: EntryKind,
    pub detected_formats: Vec<String>,
    pub copy_count: u64,
    #[serde(with = "timestamp")]
    pub first_seen: OffsetDateTime,
    #[serde(with = "timestamp")]
    pub last_seen: OffsetDateTime,
    pub byte_size: u64,
    pub sources: Vec<String>,
    pub summary: Option<String>,
    /// Only used when no text can be derived from the stored content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_text: Option<String>,
    pub version: String,
    pub relative_path: String,
    pub content_filename: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub extra: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum EntryKind {
    Text,
    Image,
    File,
    Other,
}

impl EntryKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            EntryKind::Text => "text",
            EntryKind::Image => "image",
            EntryKind::File => "file",
            EntryKind::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchIndexRecord {
    pub hash: String,
    #[serde(with = "timestamp")]
    pub first_seen: OffsetDateTime,
    #[serde(with = "timestamp")]
    pub last_seen: OffsetDateTime,
    pub kind: EntryKind,
    pub copy_count: u64,
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_text: Option<String>,
    pub detected_formats: Vec<String>,
    pub byte_size: u64,
}

pub type SearchIndex = HashMap<String, Arc<SearchIndexRecord>>;

/// One line of the append-only index log.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum IndexEvent {
    Header { version: u32 },
    Add(Arc<SearchIndexRecord>),
    Delete { hash: String },
}
