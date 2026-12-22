use crate::clipboard::mac;
use crate::util::hash::sha256_bytes;
use crate::util::text::clip_chars;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use url::Url;

#[derive(Debug, Clone)]
pub struct FileOutput {
    pub filename: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileRecord {
    pub name: String,
    pub extension: Option<String>,
    pub size: u64,
    pub source_path: PathBuf,
    pub mime: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ClipboardSnapshot {
    pub text: Option<String>,
    pub html: Option<String>,
    pub rtf: Option<Vec<u8>>,
    pub image_bytes: Option<Vec<u8>>,
    pub image_mime: Option<String>,
    pub files: Vec<FileRecord>,
    pub detected_formats: Vec<String>,
}

impl ClipboardSnapshot {
    /// Read the general pasteboard. Returns `None` when it holds nothing that
    /// can be stored.
    pub fn capture() -> Option<Self> {
        let contents = mac::read();
        let mut detected_formats = Vec::new();
        for kind in contents.types {
            if !detected_formats.contains(&kind) {
                detected_formats.push(kind);
            }
        }
        let mut files = Vec::new();
        let mut seen_paths = HashSet::new();
        for reference in &contents.files {
            for entry in reference.split('\n') {
                if let Some(path) = parse_clipboard_file_reference(entry) {
                    if seen_paths.insert(path.clone()) {
                        process_file_path(&path, &mut files);
                    }
                }
            }
        }
        if files.is_empty()
            && contents.text.is_none()
            && contents.html.is_none()
            && contents.rtf.is_none()
            && contents.png.is_none()
        {
            return None;
        }

        files.sort_by(|a, b| a.source_path.cmp(&b.source_path));
        Some(Self {
            text: contents.text,
            html: contents.html,
            rtf: contents.rtf.map(String::into_bytes),
            image_mime: contents.png.as_ref().map(|_| "image/png".to_string()),
            image_bytes: contents.png,
            files,
            detected_formats,
        })
    }

    pub fn compute_hash(&self) -> String {
        let mut hasher = Sha256::new();
        if let Some(text) = &self.text {
            hasher.update(text.as_bytes());
        }
        if let Some(html) = &self.html {
            hasher.update(html.as_bytes());
        }
        if let Some(rtf) = &self.rtf {
            hasher.update(rtf);
        }
        if let Some(bytes) = &self.image_bytes {
            hasher.update(bytes);
        }
        for record in &self.files {
            hasher.update(record.source_path.to_string_lossy().as_bytes());
            hasher.update(record.size.to_le_bytes());
            if let Some(mime) = &record.mime {
                hasher.update(mime.as_bytes());
            }
        }
        sha256_bytes(&hasher.finalize())
    }

    pub fn sources(&self) -> Vec<String> {
        self.files
            .iter()
            .map(|f| f.source_path.display().to_string())
            .collect()
    }
}

fn parse_clipboard_file_reference(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Ok(url) = Url::parse(trimmed) {
        if url.scheme() == "file" {
            return url.to_file_path().ok();
        }
    }

    Some(PathBuf::from(trimmed))
}

fn process_file_path(path: &Path, files: &mut Vec<FileRecord>) {
    if is_temporary_file(path) {
        return;
    }
    if let Ok(metadata) = fs::metadata(path) {
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());
        let extension = path.extension().map(|s| s.to_string_lossy().to_string());
        let mime = mime_guess::from_path(path).first_raw().map(String::from);
        files.push(FileRecord {
            name,
            extension,
            size: metadata.len(),
            source_path: path.to_path_buf(),
            mime,
        });
    }
}

fn is_temporary_file(path: &Path) -> bool {
    let path_str = path.to_string_lossy();
    path_str.contains("/.file/id=") || path_str.starts_with("/.file/") || path_str.contains("/tmp/")
}

pub(crate) fn human_kb(size: u64) -> String {
    format!("{:.1} KB", size as f64 / 1024.0)
}

pub(crate) fn truncate_summary(input: &str) -> String {
    clip_chars(input, 120)
}

pub(crate) fn format_file_summary(files: &[FileRecord]) -> String {
    files
        .iter()
        .map(|f| {
            let mime = f.mime.clone().unwrap_or_else(|| "file".into());
            format!(
                "{} ({} - {})",
                f.source_path.display(),
                human_kb(f.size),
                mime
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn mime_for_extension(ext: &str) -> Option<String> {
    mime_guess::from_ext(ext).first_raw().map(String::from)
}
