//! Commands that read and change the clipboard history through the API.

use crate::api::{self, LatestRequests};
use crate::{paste, visibility};
use reqwest::Method;
use serde_json::{json, Value};
use std::collections::HashMap;
use tauri::{AppHandle, State, WebviewWindow};

#[tauri::command]
pub async fn get_history(
    window: WebviewWindow,
    requests: State<'_, LatestRequests>,
    limit: usize,
    offset: usize,
    query: Option<String>,
) -> Result<Value, String> {
    let query = query.filter(|query| !query.trim().is_empty());
    let path = if query.is_some() { "/search" } else { "/items" };
    let mut request = api::get(path)
        .query(&[("count", limit), ("offset", offset)])
        .query(&[("compact", "true"), ("sort", "date"), ("order", "desc")]);
    if let Some(query) = query {
        request = request.query(&[("query", query)]);
    }
    requests
        .run(window.label(), "history", api::json(request))
        .await
}

#[tauri::command]
pub async fn get_stats() -> Result<Value, String> {
    api::json(api::get("/stats")).await
}

#[tauri::command]
pub async fn get_preview_content(
    window: WebviewWindow,
    requests: State<'_, LatestRequests>,
    id: String,
) -> Result<Value, String> {
    let request = api::get(&api::item_path(&id, "preview")).query(&[("interactive", false)]);
    requests
        .run(window.label(), "preview", api::json(request))
        .await
}

#[tauri::command]
pub async fn get_item_text(
    window: WebviewWindow,
    requests: State<'_, LatestRequests>,
    id: String,
) -> Result<Value, String> {
    let request = api::get(&api::item_path(&id, "text"));
    requests
        .run(window.label(), "text", api::json(request))
        .await
}

/// Stop loading the preview of an item that is no longer selected.
#[tauri::command]
pub fn cancel_preview(window: WebviewWindow, requests: State<'_, LatestRequests>) {
    requests.cancel(window.label(), "preview");
    requests.cancel(window.label(), "text");
}

#[tauri::command]
pub async fn copy_item(app: AppHandle, id: String, plain: bool) -> Result<(), String> {
    copy(&id, plain).await?;
    visibility::hide(&app)
}

#[tauri::command]
pub async fn paste_item(app: AppHandle, id: String, plain: bool) -> Result<(), String> {
    // Hide first, so the app that receives the paste gets the focus back early.
    visibility::hide(&app)?;
    copy(&id, plain).await?;
    paste::paste_into_active_app(&app).await
}

async fn copy(id: &str, plain: bool) -> Result<(), String> {
    let action = if plain { "copy_plain" } else { "copy" };
    api::send(api::post(&api::item_path(id, action))).await?;
    Ok(())
}

/// Returns the edited item. Its id differs from the previous one. Formats
/// without a text are removed.
#[tauri::command]
pub async fn edit_item(
    id: String,
    formats: HashMap<String, Option<String>>,
) -> Result<Value, String> {
    let request = api::request(Method::PATCH, &api::item_path(&id, ""));
    api::json(request.json(&json!({ "formats": formats }))).await
}

#[tauri::command]
pub async fn delete_all_items() -> Result<u64, String> {
    let request = api::request(Method::DELETE, "/items").query(&[("confirm", true)]);
    let result = api::json(request).await?;
    Ok(result["deleted"].as_u64().unwrap_or(0))
}

#[tauri::command]
pub async fn export_items(path: String) -> Result<(), String> {
    let mut export = api::json(api::get("/export")).await?;
    let Value::String(data) = export["data"].take() else {
        return Err("The export is empty".to_string());
    };
    tokio::fs::write(&path, data)
        .await
        .map_err(|e| format!("Failed to write {path}: {e}"))
}

/// Returns how many items were imported and how many failed.
#[tauri::command]
pub async fn import_items(path: String) -> Result<Value, String> {
    let data = tokio::fs::read_to_string(&path)
        .await
        .map_err(|e| format!("Failed to read {path}: {e}"))?;
    api::json(api::post("/import").json(&json!({ "data": data }))).await
}

#[tauri::command]
pub async fn get_data_dir() -> Result<String, String> {
    directory(api::get("/dir")).await
}

#[tauri::command]
pub async fn set_data_dir(path: String, move_items: bool) -> Result<String, String> {
    let mode = if move_items { "move" } else { "update" };
    directory(api::post("/dir").json(&json!({ "mode": mode, "path": path }))).await
}

async fn directory(request: reqwest::RequestBuilder) -> Result<String, String> {
    let response = api::json(request).await?;
    response["path"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "The clipboard service did not return a directory".to_string())
}
