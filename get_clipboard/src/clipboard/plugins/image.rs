use std::fs;

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde_json::json;

use crate::clipboard::snapshot::{ClipboardSnapshot, FileOutput, human_kb, mime_for_extension};
use crate::data::model::EntryKind;

use super::{
    ClipboardJsonFormat, ClipboardPlugin, DisplayContent, ImageDisplay, PluginCapture,
    PluginContext, PluginImport, StoredFile,
};
use crate::clipboard::mac::{ClipboardContent, convert_to_png};

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

pub static IMAGE_PLUGIN: &ImagePlugin = &ImagePlugin;

pub struct ImagePlugin;

impl ClipboardPlugin for ImagePlugin {
    fn id(&self) -> &'static str {
        "image"
    }

    fn kind(&self) -> &'static str {
        "image"
    }

    fn priority(&self) -> u8 {
        1
    }

    fn entry_kind(&self) -> EntryKind {
        EntryKind::Image
    }

    fn matches(&self, snapshot: &ClipboardSnapshot) -> bool {
        snapshot
            .image_bytes
            .as_ref()
            .map(|bytes| !bytes.is_empty())
            .unwrap_or(false)
    }

    fn capture(&self, snapshot: &ClipboardSnapshot) -> Option<PluginCapture> {
        let bytes = snapshot.image_bytes.as_ref()?.clone();
        if bytes.is_empty() {
            return None;
        }

        let reader = image::ImageReader::new(std::io::Cursor::new(&bytes))
            .with_guessed_format()
            .ok()?;
        let (width, height) = reader.into_dimensions().ok()?;

        let mime = snapshot
            .image_mime
            .clone()
            .or_else(|| mime_for_extension("png"))
            .unwrap_or_else(|| "image/png".into());

        let files = vec![FileOutput {
            filename: "image__full.png".to_string(),
            bytes: bytes.clone(),
        }];

        Some(PluginCapture {
            plugin_id: self.id(),
            kind: self.kind(),
            entry_kind: self.entry_kind(),
            priority: self.priority(),
            summary: Some(format!(
                "Image {}x{} [{} - {}]",
                width,
                height,
                human_kb(bytes.len() as u64),
                mime
            )),
            files,
            metadata: json!({
                "width": width,
                "height": height,
                "mime": mime,
                "byteSize": bytes.len(),
            }),
            byte_size: bytes.len() as u64,
            sources: Vec::new(),
        })
    }

    fn to_clipboard_items(&self, ctx: &PluginContext<'_>) -> Result<Vec<ClipboardContent>> {
        let file = primary_file(ctx)?;
        Ok(vec![ClipboardContent::Png(file.read_bytes()?)])
    }

    fn display_content(&self, ctx: &PluginContext<'_>) -> Result<DisplayContent> {
        let file = primary_file(ctx)?;
        let fallback = ctx
            .metadata
            .summary
            .clone()
            .or_else(|| Some("(image item)".into()));
        Ok(DisplayContent::Image(ImageDisplay {
            path: file.path.clone(),
            fallback,
        }))
    }

    fn export_json(&self, ctx: &PluginContext<'_>) -> Result<serde_json::Value> {
        let file = primary_file(ctx)?;
        let bytes = fs::read(&file.path)
            .with_context(|| format!("Failed to read {}", file.path.display()))?;
        let mime = ctx
            .plugin_meta
            .get("mime")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("image/png");
        let data_url = format!("data:{};base64,{}", mime, BASE64.encode(bytes));
        Ok(serde_json::Value::String(data_url))
    }

    fn import_json(&self, format: &ClipboardJsonFormat) -> Result<PluginImport> {
        let data_url = format
            .data
            .as_str()
            .map(|value| value.to_string())
            .ok_or_else(|| anyhow!("image plugin expects data URL string"))?;

        let (source_mime, raw_bytes) = decode_data_url(&data_url)?;
        let png_bytes = if raw_bytes.starts_with(PNG_SIGNATURE) {
            raw_bytes
        } else {
            convert_to_png(&raw_bytes)?
        };
        // Decoding everything makes sure that the image is not damaged.
        let decoded = image::load_from_memory(&png_bytes).context("Failed to decode the image")?;
        let (width, height) = (decoded.width(), decoded.height());
        let png_size = png_bytes.len();

        let stored_mime = "image/png";
        let summary = Some(format!(
            "Image {}x{} [{} - {}]",
            width,
            height,
            human_kb(png_size as u64),
            source_mime
        ));

        let files = vec![FileOutput {
            filename: "image__full.png".to_string(),
            bytes: png_bytes.clone(),
        }];

        let mut capture = PluginCapture {
            plugin_id: self.id(),
            kind: self.kind(),
            entry_kind: self.entry_kind(),
            priority: self.priority(),
            summary,
            files,
            metadata: json!({
                "width": width,
                "height": height,
                "mime": stored_mime,
                "byteSize": png_size,
            }),
            byte_size: png_size as u64,
            sources: Vec::new(),
        };
        capture.finalize_metadata();

        Ok(PluginImport {
            capture,
            clipboard_contents: vec![ClipboardContent::Png(png_bytes)],
        })
    }

    fn detail_log(&self, ctx: &PluginContext<'_>) -> Result<Vec<(String, String)>> {
        let width = ctx
            .plugin_meta
            .get("width")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let height = ctx
            .plugin_meta
            .get("height")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let mime = ctx
            .plugin_meta
            .get("mime")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("image/png");
        Ok(vec![
            ("kind".into(), self.kind().into()),
            ("dimensions".into(), format!("{}x{}", width, height)),
            ("mime".into(), mime.into()),
        ])
    }

    fn get_preview_data(&self, ctx: &PluginContext<'_>) -> Result<serde_json::Value> {
        let src = self.export_json(ctx)?;
        let width = ctx
            .plugin_meta
            .get("width")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let height = ctx
            .plugin_meta
            .get("height")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let dimensions = if width > 0 && height > 0 {
            format!("{} x {} px", width, height)
        } else {
            String::new()
        };

        Ok(json!({
            "content": src,
            "dimensions": dimensions
        }))
    }
}

fn primary_file<'a>(ctx: &'a PluginContext<'a>) -> Result<&'a StoredFile> {
    ctx.stored_files
        .first()
        .ok_or_else(|| anyhow!("image plugin missing stored file"))
}

fn decode_data_url(input: &str) -> Result<(String, Vec<u8>)> {
    let trimmed = input.trim();
    let Some(rest) = trimmed.strip_prefix("data:") else {
        bail!("image data must be a data URI");
    };
    let mut parts = rest.splitn(2, ',');
    let header = parts.next().unwrap_or("");
    let payload = parts
        .next()
        .ok_or_else(|| anyhow!("image data URI missing payload"))?;

    let mut mime = "application/octet-stream";
    let mut base64 = false;
    for segment in header.split(';') {
        let token = segment.trim();
        if token.is_empty() {
            continue;
        }
        if token.eq_ignore_ascii_case("base64") {
            base64 = true;
        } else {
            mime = token;
        }
    }

    if !base64 {
        bail!("image data URI must be base64 encoded");
    }

    let bytes = BASE64
        .decode(payload.as_bytes())
        .map_err(|err| anyhow!("Failed to decode image payload: {err}"))?;
    Ok((mime.to_string(), bytes))
}
