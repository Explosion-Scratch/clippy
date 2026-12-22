//! HTTP API for the app, the dashboard and scripts. Only reachable from this Mac.

mod changes;
mod guard;

use axum::{
    Json, Router,
    extract::{Path, Query},
    http::{StatusCode, header},
    middleware,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use include_dir::{Dir, include_dir};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::net::SocketAddr;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::{LazyLock, OnceLock};

use anyhow::{Context, Result};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use handlebars::Handlebars;

use crate::clipboard::plugins;
use crate::data::index;
use crate::data::model::{EntryKind, EntryMetadata};
use crate::data::stats::{self, Stats};
use crate::data::store::{self, HistoryItem, Located};
use crate::search::{SearchOptions, SelectionFilter, SortDirection, SortOrder};
use crate::util::cancel::CancelFlag;
use crate::util::paste;
use crate::util::text::clip_chars;
use crate::util::time::{Date, format_iso, now, parse_day, to_local};

use tokio::net::TcpListener;

/// Large enough for exports that contain many images.
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024 * 1024;
const DEFAULT_SEARCH_COUNT: usize = 50;

const API_DOCS: &str = include_str!("../../API.md");

static FRONTEND_DIST: Dir = include_dir!("$CARGO_MANIFEST_DIR/frontend-dist");
static TEMPLATES: Dir = include_dir!("$CARGO_MANIFEST_DIR/templates");

static HANDLEBARS: LazyLock<Handlebars<'static>> = LazyLock::new(|| {
    let mut hb = Handlebars::new();
    for file in TEMPLATES.files() {
        if let (Some(name), Some(content)) = (file.path().to_str(), file.contents_utf8()) {
            if name.ends_with(".hbs") {
                let _ = hb.register_template_string(name, content);
            } else {
                let _ = hb.register_partial(name, content);
            }
        }
    }
    hb
});

static API_START_TIME: OnceLock<i64> = OnceLock::new();
static API_PORT: OnceLock<u16> = OnceLock::new();

/// Serve until the process is stopped or, with `exit_with_parent`, until the
/// app that started it is gone.
pub async fn serve(port: u16, exit_with_parent: bool) -> Result<()> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = TcpListener::bind(addr)
        .await
        .with_context(|| format!("Failed to listen on {addr}"))?;
    println!("API listening on http://{addr}");
    println!("Dashboard available at http://{addr}/dashboard");
    let _ = API_START_TIME.set(now().unix_timestamp());
    let _ = API_PORT.set(port);

    // The first start after an update may have to migrate the history, so the
    // API answers right away and requests wait for the index if necessary.
    tokio::task::spawn_blocking(|| {
        if let Err(error) = index::reconcile() {
            eprintln!("Failed to prepare the history: {error:#}");
        }
    });
    changes::start();
    if exit_with_parent {
        std::thread::spawn(wait_for_parent);
    }

    axum::serve(listener, router().into_make_service()).await?;
    Ok(())
}

/// The app keeps the standard input of its API process open. It closes when
/// the app quits, however that happens.
fn wait_for_parent() {
    let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
    std::process::exit(0);
}

fn router() -> Router {
    Router::new()
        .route("/", get(get_docs))
        .route("/version", get(get_version))
        .route("/dashboard", get(|| async { dashboard_file("index.html") }))
        .route(
            "/dashboard/",
            get(|| async { dashboard_file("index.html") }),
        )
        .route(
            "/dashboard/*path",
            get(|Path(path): Path<String>| async move { dashboard_file(&path) }),
        )
        .route("/items", get(get_items).delete(delete_all_items))
        .route("/item/:selector/data", get(get_item_data))
        .route("/item/:selector/text", get(get_item_text))
        .route(
            "/item/:selector",
            get(get_item)
                .delete(delete_item)
                .put(put_item)
                .patch(patch_item),
        )
        .route("/item/:selector/preview", get(preview_item))
        .route("/item/:selector/copy", post(copy_item))
        .route("/item/:selector/copy_plain", post(copy_item_plain))
        .route("/item/:selector/paste", post(paste_item))
        .route("/item/:selector/paste_plain", post(paste_item_plain))
        .route("/search", get(search_items))
        .route("/stats", get(get_stats))
        .route("/mtime", get(get_mtime))
        .route("/changes", get(changes::wait_for_change))
        .route("/dir", get(get_dir).post(update_dir))
        .route("/copy", post(copy_payload))
        .route("/save", post(save_payload))
        .route("/export", get(export_items))
        .route("/import", post(import_items))
        .layer(axum::extract::DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(middleware::from_fn(guard::reject_foreign_requests))
}

/// Run blocking work outside the async runtime. When the client disconnects,
/// axum drops the handler, which drops the guard and cancels the work.
async fn run<R: Send + 'static>(
    work: impl FnOnce(&CancelFlag) -> Result<R, ApiError> + Send + 'static,
) -> Result<R, ApiError> {
    let cancel = CancelFlag::default();
    let _guard = cancel.cancel_on_drop();
    tokio::task::spawn_blocking(move || {
        // It may have waited in the queue for longer than the client did.
        cancel.check()?;
        work(&cancel)
    })
    .await
    .context("The request was interrupted")?
}

async fn get_docs() -> impl IntoResponse {
    let port = API_PORT.get().copied().unwrap_or(3016);
    let docs = API_DOCS.replace("{{URL}}", &format!("http://127.0.0.1:{port}"));
    ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], docs)
}

fn dashboard_file(path: &str) -> Response {
    let Some(file) = FRONTEND_DIST.get_file(path) else {
        return (StatusCode::NOT_FOUND, "File not found").into_response();
    };
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    ([(header::CONTENT_TYPE, mime.to_string())], file.contents()).into_response()
}

#[derive(Debug, Deserialize)]
struct ItemsQuery {
    ids: Option<String>,
    #[serde(flatten)]
    list: ListQuery,
}

/// Values stay strings here because flattened query parameters lose their type.
#[derive(Debug, Default, Deserialize)]
struct ListQuery {
    query: Option<String>,
    offset: Option<String>,
    count: Option<String>,
    formats: Option<String>,
    sort: Option<String>,
    order: Option<String>,
    /// Only items that were new between these days, for example `2026-05-31`.
    added_from: Option<String>,
    added_to: Option<String>,
    /// Hours (0-23) and days of the week (1-7 from Monday) in which items were
    /// new, for example `9-17` or `6`.
    added_hours: Option<String>,
    added_weekdays: Option<String>,
    /// Return thumbnails and text excerpts instead of full contents.
    compact: Option<String>,
}

impl ListQuery {
    fn number(value: Option<&String>, name: &str) -> Result<Option<usize>, ApiError> {
        value
            .map(|value| value.parse())
            .transpose()
            .map_err(|_| ApiError::BadRequest(format!("{name} must be a number")))
    }

    fn added(&self) -> Result<Option<(Date, Date)>, ApiError> {
        let day = |value: Option<&String>| {
            value
                .map(|value| parse_day(value))
                .transpose()
                .map_err(|error| ApiError::BadRequest(format!("{error:#}")))
        };
        let from = day(self.added_from.as_ref())?;
        let to = day(self.added_to.as_ref())?;
        Ok((from.is_some() || to.is_some())
            .then(|| (from.unwrap_or(Date::MIN), to.unwrap_or(Date::MAX))))
    }

    fn cycle(
        value: Option<&String>,
        name: &str,
        allowed: RangeInclusive<u8>,
    ) -> Result<Option<(u8, u8)>, ApiError> {
        let Some(value) = value else {
            return Ok(None);
        };
        let (first, last) = value.split_once('-').unwrap_or((value, value));
        match (first.trim().parse(), last.trim().parse()) {
            (Ok(first), Ok(last)) if allowed.contains(&first) && allowed.contains(&last) => {
                Ok(Some((first, last)))
            }
            _ => Err(ApiError::BadRequest(format!(
                "{name} must be a number or a range between {} and {}",
                allowed.start(),
                allowed.end()
            ))),
        }
    }

    fn is_compact(&self) -> bool {
        self.compact.as_deref() == Some("true")
    }

    fn options(&self) -> Result<SearchOptions, ApiError> {
        let query = self.query.as_deref().unwrap_or_default();
        let (query, regex, mut filter) = crate::search::parse_search_query(query, false);
        add_formats(&mut filter, self.formats.as_deref());
        Ok(SearchOptions {
            query: Some(query),
            regex,
            filter,
            offset: Self::number(self.offset.as_ref(), "offset")?.unwrap_or(0),
            limit: Self::number(self.count.as_ref(), "count")?,
            added: self.added()?,
            added_hours: Self::cycle(self.added_hours.as_ref(), "added_hours", 0..=23)?,
            added_weekdays: Self::cycle(self.added_weekdays.as_ref(), "added_weekdays", 1..=7)?,
            sort: match self.sort.as_deref() {
                Some("copies") => SortOrder::Copies,
                Some("size") => SortOrder::Size,
                Some("type") => SortOrder::Type,
                Some("relevance") => SortOrder::Relevance,
                _ => SortOrder::Date,
            },
            order: match self.order.as_deref() {
                Some("asc" | "ascending") => SortDirection::Asc,
                _ => SortDirection::Desc,
            },
            ..Default::default()
        })
    }
}

fn add_formats(filter: &mut SelectionFilter, formats: Option<&str>) {
    for format in formats.unwrap_or_default().split(',').map(str::trim) {
        match format.to_lowercase().as_str() {
            "" => {}
            "text" => filter.include_text = true,
            "image" => filter.include_image = true,
            "file" | "files" => filter.include_file = true,
            "html" => filter.include_html = true,
            "other" => filter.include_other = true,
            other => filter.include_formats.push(other.to_string()),
        }
    }
}

async fn get_items(
    Query(params): Query<ItemsQuery>,
) -> Result<Json<Vec<plugins::ClipboardJsonItem>>, ApiError> {
    if let Some(ids) = params.ids {
        let compact = params.list.is_compact();
        return run(move |cancel| {
            ids.split(',')
                .map(str::trim)
                .filter(|selector| !selector.is_empty())
                .map(|selector| {
                    cancel.check()?;
                    let located = locate(selector, &SelectionFilter::default())?;
                    let metadata = store::load_metadata(&located.hash)?;
                    Ok(item_json(
                        &metadata,
                        located.offset,
                        located.global_offset,
                        compact,
                    )?)
                })
                .collect::<Result<_, ApiError>>()
                .map(Json)
        })
        .await;
    }
    list_items(params.list).await
}

async fn search_items(
    Query(mut params): Query<ListQuery>,
) -> Result<Json<Vec<plugins::ClipboardJsonItem>>, ApiError> {
    params
        .count
        .get_or_insert_with(|| DEFAULT_SEARCH_COUNT.to_string());
    list_items(params).await
}

async fn list_items(params: ListQuery) -> Result<Json<Vec<plugins::ClipboardJsonItem>>, ApiError> {
    let options = params.options()?;
    let compact = params.is_compact();
    run(move |cancel| {
        let mut items = Vec::new();
        store::stream_history_items(&options, cancel, |item| {
            // One damaged item must not make the whole list unavailable.
            match item_json(&item.metadata, item.offset, item.global_offset, compact) {
                Ok(json) => items.push(json),
                Err(error) => eprintln!("Skipped item {}: {error:#}", item.metadata.hash),
            }
            Ok(true)
        })
        .map_err(|error| match error.downcast_ref::<regex::Error>() {
            Some(_) => ApiError::BadRequest(format!("{error:#}")),
            None => ApiError::Internal(error),
        })?;
        Ok(Json(items))
    })
    .await
}

#[derive(Debug)]
enum ApiError {
    NotFound(String),
    BadRequest(String),
    Internal(anyhow::Error),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        match self {
            ApiError::NotFound(message) => {
                (StatusCode::NOT_FOUND, Json(json!({ "error": message }))).into_response()
            }
            ApiError::BadRequest(message) => {
                (StatusCode::BAD_REQUEST, Json(json!({ "error": message }))).into_response()
            }
            ApiError::Internal(error) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": error.to_string() })),
            )
                .into_response(),
        }
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(error: anyhow::Error) -> Self {
        ApiError::Internal(error)
    }
}

#[derive(Debug, Deserialize)]
struct ItemQuery {
    formats: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DirUpdateRequest {
    mode: String,
    path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DirResponse {
    path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MtimeResponse {
    last_modified: Option<String>,
    id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct VersionResponse {
    version: &'static str,
    api_start_time: Option<i64>,
    api_start_time_iso: Option<String>,
}

fn locate(selector: &str, filter: &SelectionFilter) -> Result<Located, ApiError> {
    store::find_item(selector, filter)?
        .ok_or_else(|| ApiError::NotFound(format!("Unknown item {selector}")))
}

fn locate_any(selector: &str) -> Result<Located, ApiError> {
    locate(selector, &SelectionFilter::default())
}

async fn get_item(
    Path(selector): Path<String>,
    Query(params): Query<ItemQuery>,
) -> Result<Json<plugins::ClipboardJsonItem>, ApiError> {
    run(move |_| {
        let mut filter = SelectionFilter::default();
        add_formats(&mut filter, params.formats.as_deref());
        let located = locate(&selector, &filter)?;
        let metadata = store::load_metadata(&located.hash)?;
        Ok(Json(item_json(
            &metadata,
            located.offset,
            located.global_offset,
            false,
        )?))
    })
    .await
}

async fn get_item_data(
    Path(selector): Path<String>,
    Query(params): Query<ItemQuery>,
) -> Result<Json<plugins::ClipboardJsonFullItem>, ApiError> {
    run(move |_| {
        let mut filter = SelectionFilter::default();
        add_formats(&mut filter, params.formats.as_deref());
        let located = locate(&selector, &filter)?;
        let metadata = store::load_metadata(&located.hash)?;
        Ok(Json(full_item_json(&metadata, Some(&located))?))
    })
    .await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PreviewResponse {
    kind: &'static str,
    formats_order: Vec<String>,
    data: HashMap<String, PreviewData>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PreviewData {
    html: String,
    text: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PreviewQuery {
    interactive: Option<bool>,
}

async fn preview_item(
    Path(selector): Path<String>,
    Query(params): Query<PreviewQuery>,
) -> Result<Json<PreviewResponse>, ApiError> {
    let interactive = params.interactive.unwrap_or(true);
    run(move |cancel| {
        let metadata = store::load_metadata(&locate_any(&selector)?.hash)?;
        let item_dir = store::item_dir(&metadata.hash)?;
        cancel.check()?;

        // `RandomState` has random keys, so copied markup can't guess the nonce.
        let nonce = format!("{:x}", RandomState::new().hash_one(&metadata.hash));
        let mut data = HashMap::new();
        let mut formats_order = Vec::new();
        for mut format in plugins::build_preview_formats(&metadata, &item_dir, cancel)? {
            cancel.check()?;
            if let Some(context) = format.data.as_object_mut() {
                context.insert("interactive".to_string(), json!(interactive));
                context.insert("nonce".to_string(), json!(nonce));
            }
            let html = HANDLEBARS
                .render(&format.template_name, &format.data)
                .with_context(|| format!("Failed to render {}", format.template_name))?;
            formats_order.push(format.plugin_id.clone());
            data.insert(
                format.plugin_id,
                PreviewData {
                    html,
                    text: format.text,
                },
            );
        }
        Ok(Json(PreviewResponse {
            kind: metadata.kind.as_str(),
            formats_order,
            data,
        }))
    })
    .await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct TextResponse {
    text: Option<String>,
    /// Set when the text is markup because the item has no plain text.
    #[serde(skip_serializing_if = "Option::is_none")]
    is_raw: Option<bool>,
}

async fn get_item_text(Path(selector): Path<String>) -> Result<Json<TextResponse>, ApiError> {
    run(move |_| {
        let item_dir = store::item_dir(&locate_any(&selector)?.hash)?;
        let read = |name: &str| std::fs::read_to_string(item_dir.join(name)).ok();
        let plain = read("text__content.txt");
        let is_raw = plain.is_none().then_some(true);
        let text = plain.or_else(|| read("html__content.html"));
        Ok(Json(TextResponse {
            is_raw: is_raw.filter(|_| text.is_some()),
            text,
        }))
    })
    .await
}

async fn copy_item(selector: Path<String>) -> ItemResult {
    use_item(selector, store::copy_item).await
}

async fn copy_item_plain(selector: Path<String>) -> ItemResult {
    use_item(selector, store::copy_item_plain).await
}

async fn paste_item(selector: Path<String>) -> ItemResult {
    let item = use_item(selector, store::copy_item).await?;
    run(|_| Ok(paste::simulate_paste()?)).await?;
    Ok(item)
}

async fn paste_item_plain(selector: Path<String>) -> ItemResult {
    let item = use_item(selector, store::copy_item_plain).await?;
    run(|_| Ok(paste::simulate_paste()?)).await?;
    Ok(item)
}

/// Count a use without touching the clipboard.
async fn put_item(selector: Path<String>) -> ItemResult {
    use_item(selector, store::touch_item).await
}

type ItemResult = Result<Json<plugins::ClipboardJsonItem>, ApiError>;

async fn use_item(
    Path(selector): Path<String>,
    action: fn(&str) -> Result<EntryMetadata>,
) -> ItemResult {
    run(move |_| {
        let metadata = action(&locate_any(&selector)?.hash)?;
        // Using an item moves it to the top.
        Ok(Json(item_json(&metadata, 0, 0, true)?))
    })
    .await
}

async fn delete_item(Path(selector): Path<String>) -> Result<StatusCode, ApiError> {
    run(move |_| {
        store::delete_entry(&locate_any(&selector)?.hash)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[derive(Debug, Deserialize)]
struct DeleteAllQuery {
    confirm: Option<bool>,
}

async fn delete_all_items(Query(params): Query<DeleteAllQuery>) -> Result<Json<Value>, ApiError> {
    if params.confirm != Some(true) {
        return Err(ApiError::BadRequest(
            "Add confirm=true to delete the whole history".into(),
        ));
    }
    run(|_| Ok(Json(json!({ "deleted": store::delete_all()? })))).await
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EditItemRequest {
    /// New text per format. `null` removes a format.
    formats: HashMap<String, Option<String>>,
    /// Add the edited version as a new item instead of replacing this one.
    #[serde(default)]
    keep_original: bool,
}

async fn patch_item(
    Path(selector): Path<String>,
    Json(payload): Json<EditItemRequest>,
) -> Result<Json<plugins::ClipboardJsonFullItem>, ApiError> {
    run(move |_| {
        let hash = locate_any(&selector)?.hash;
        let metadata = store::load_metadata(&hash)?;
        let mut item = full_item_json(&metadata, None)?;
        for (plugin_id, text) in payload.formats {
            let Some(text) = text else {
                item.formats.retain(|format| format.plugin_id != plugin_id);
                // Derived again from the formats that are left.
                item.detected_formats.clear();
                continue;
            };
            let is_editable =
                plugins::plugin_by_id(&plugin_id).is_some_and(|plugin| plugin.is_editable());
            let format = item
                .formats
                .iter_mut()
                .find(|format| format.plugin_id == plugin_id && is_editable)
                .ok_or_else(|| {
                    ApiError::BadRequest(format!("This item has no editable {plugin_id} format"))
                })?;
            format.data = Value::String(text);
            format.metadata = Value::Null;
        }
        if item.formats.is_empty() {
            return Err(ApiError::BadRequest(
                "An item needs at least one format".into(),
            ));
        }
        // The id is derived from the contents and changes with them.
        item.id = None;
        item.summary = None;
        item.search_text = None;
        item.sources = vec!["edit".to_string()];

        if payload.keep_original {
            item.date = None;
            item.first_date = None;
            item.copy_count = None;
        }

        // The original is only removed once the edited version is stored.
        let edited = store::store_json_item(&item)?;
        if edited.hash != hash && !payload.keep_original {
            store::delete_entry(&hash)?;
        }
        let located = locate_any(&edited.hash)?;
        Ok(Json(full_item_json(&edited, Some(&located))?))
    })
    .await
}

async fn get_stats() -> Result<Json<Stats>, ApiError> {
    run(|_| Ok(Json(stats::compute(&*index::ordered_records()?, now())))).await
}

async fn get_mtime() -> Result<Json<MtimeResponse>, ApiError> {
    run(|_| {
        let records = index::ordered_records()?;
        let newest = records.first();
        Ok(Json(MtimeResponse {
            last_modified: newest.map(|record| format_iso(record.last_seen)),
            id: newest.map(|record| record.hash.clone()),
        }))
    })
    .await
}

async fn get_version() -> Json<VersionResponse> {
    let api_start_time = API_START_TIME.get().copied();
    Json(VersionResponse {
        version: env!("CARGO_PKG_VERSION"),
        api_start_time,
        api_start_time_iso: api_start_time
            .and_then(|seconds| time::OffsetDateTime::from_unix_timestamp(seconds).ok())
            .map(format_iso),
    })
}

fn dir_response(path: PathBuf) -> Json<DirResponse> {
    Json(DirResponse {
        path: path.display().to_string(),
    })
}

async fn get_dir() -> Result<Json<DirResponse>, ApiError> {
    Ok(dir_response(index::data_dir()?))
}

async fn update_dir(Json(payload): Json<DirUpdateRequest>) -> Result<Json<DirResponse>, ApiError> {
    let target = PathBuf::from(&payload.path);
    if !target.is_absolute() {
        return Err(ApiError::BadRequest("path must be absolute".into()));
    }
    let action = match payload.mode.as_str() {
        "move" => store::move_data_dir,
        "update" => store::use_data_dir,
        other => return Err(ApiError::BadRequest(format!("Unsupported mode {other}"))),
    };
    let path = run(move |_| Ok(action(&target)?)).await?;
    changes::watch_data_dir();
    Ok(dir_response(path))
}

async fn copy_payload(
    Json(payload): Json<plugins::ClipboardJsonFullItem>,
) -> Result<StatusCode, ApiError> {
    run(move |_| {
        store::copy_json_item(&payload)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

async fn save_payload(
    Json(payload): Json<plugins::ClipboardJsonFullItem>,
) -> Result<Json<plugins::ClipboardJsonFullItem>, ApiError> {
    run(move |_| {
        let metadata = store::store_json_item(&payload)?;
        let located = locate_any(&metadata.hash)?;
        Ok(Json(full_item_json(&metadata, Some(&located))?))
    })
    .await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportResponse {
    version: String,
    recommended_file_name: String,
    data: String,
}

#[derive(Debug, Deserialize)]
struct ImportRequest {
    data: String,
}

#[derive(Debug, Serialize)]
struct ImportResponse {
    imported: usize,
    errors: usize,
}

async fn export_items() -> Result<Json<ExportResponse>, ApiError> {
    run(|cancel| {
        let mut items = Vec::new();
        store::stream_history_items(&SearchOptions::default(), cancel, |item: HistoryItem| {
            match full_item_json(&item.metadata, None) {
                Ok(json) => items.push(json),
                Err(error) => eprintln!("Skipped item {}: {error:#}", item.metadata.hash),
            }
            Ok(true)
        })?;
        let today = to_local(now()).date();
        Ok(Json(ExportResponse {
            version: env!("CARGO_PKG_VERSION").to_string(),
            recommended_file_name: format!("clipboard-export-{today}.json"),
            data: serde_json::to_string(&items).context("Failed to encode the export")?,
        }))
    })
    .await
}

async fn import_items(
    Json(payload): Json<ImportRequest>,
) -> Result<Json<ImportResponse>, ApiError> {
    // An import runs to the end even if the client leaves.
    tokio::task::spawn_blocking(move || {
        let items = plugins::parse_export(&payload.data)
            .map_err(|error| ApiError::BadRequest(format!("Invalid import data: {error:#}")))?;
        let mut response = ImportResponse {
            imported: 0,
            errors: 0,
        };
        for item in items {
            match store::store_json_item(&item) {
                Ok(_) => response.imported += 1,
                Err(error) => {
                    eprintln!("Failed to import an item: {error:#}");
                    response.errors += 1;
                }
            }
        }
        Ok(Json(response))
    })
    .await
    .context("The import was interrupted")?
}

/// Item with its primary format. Compact items carry a thumbnail or an excerpt
/// instead of the full content, which can be many megabytes.
fn item_json(
    metadata: &EntryMetadata,
    offset: usize,
    global_offset: usize,
    compact: bool,
) -> Result<plugins::ClipboardJsonItem> {
    const EXCERPT_CHARS: usize = 300;
    let item_dir = store::item_dir(&metadata.hash)?;
    if !compact {
        return plugins::build_json_item_with_preference(
            metadata,
            &item_dir,
            offset,
            None,
            Some(global_offset),
        );
    }
    let data = match metadata.kind {
        EntryKind::Image => store::thumbnail(metadata)
            .map(|png| format!("data:image/png;base64,{}", BASE64.encode(png)))
            .map_or(Value::Null, Value::String),
        EntryKind::File => json!(store::resolved_file_paths(metadata)),
        EntryKind::Text | EntryKind::Other => {
            json!(clip_chars(
                metadata.summary.as_deref().unwrap_or_default(),
                EXCERPT_CHARS
            ))
        }
    };
    Ok(plugins::json_item(
        metadata,
        &item_dir,
        metadata.kind.as_str(),
        data,
        offset,
        Some(global_offset),
    ))
}

fn full_item_json(
    metadata: &EntryMetadata,
    located: Option<&Located>,
) -> Result<plugins::ClipboardJsonFullItem> {
    plugins::build_full_json_item(
        metadata,
        &store::item_dir(&metadata.hash)?,
        located.map(|located| located.offset),
        located.map(|located| located.global_offset),
    )
}
