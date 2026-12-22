//! Client for the local `get_clipboard` API.

use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use reqwest::{Client, Method, RequestBuilder, Response};
use serde_json::Value;
use std::collections::HashMap;
use std::future::Future;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::oneshot;

pub const API_PORT: u16 = 3016;
const API_BASE: &str = "http://127.0.0.1:3016";

/// Returned to a caller whose request was replaced by a newer one.
const CANCELLED: &str = "cancelled";

/// Shared, so connections are reused. System proxies must not see local traffic.
static CLIENT: LazyLock<Client> = LazyLock::new(|| {
    Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(5))
        .build()
        .unwrap_or_default()
});

fn encode(id: &str) -> impl std::fmt::Display + '_ {
    utf8_percent_encode(id, NON_ALPHANUMERIC)
}

pub fn dashboard_url(item: Option<&str>) -> String {
    match item {
        Some(id) => format!("{API_BASE}/dashboard?item={}", encode(id)),
        None => format!("{API_BASE}/dashboard"),
    }
}

/// Path of an item or, with `action`, of something that can be done with it.
pub fn item_path(id: &str, action: &str) -> String {
    let id = encode(id);
    if action.is_empty() {
        format!("/item/{id}")
    } else {
        format!("/item/{id}/{action}")
    }
}

pub fn request(method: Method, path: &str) -> RequestBuilder {
    CLIENT.request(method, format!("{API_BASE}{path}"))
}

pub fn get(path: &str) -> RequestBuilder {
    request(Method::GET, path)
}

pub fn post(path: &str) -> RequestBuilder {
    request(Method::POST, path)
}

/// Send a request and turn error statuses into the message from the API.
pub async fn send(request: RequestBuilder) -> Result<Response, String> {
    let response = request
        .send()
        .await
        .map_err(|e| format!("The clipboard service did not answer: {e}"))?;
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let body: Value = response.json().await.unwrap_or_default();
    Err(body["error"]
        .as_str()
        .map_or_else(|| format!("API error: {status}"), str::to_string))
}

pub async fn json(request: RequestBuilder) -> Result<Value, String> {
    send(request)
        .await?
        .json()
        .await
        .map_err(|e| format!("Unexpected answer from the clipboard service: {e}"))
}

/// Keeps only the newest request of each kind per window. Dropping a request
/// closes its connection, which makes the API stop working on it.
#[derive(Default)]
pub struct LatestRequests(Mutex<HashMap<(String, &'static str), oneshot::Sender<()>>>);

impl LatestRequests {
    pub async fn run<T>(
        &self,
        window: &str,
        kind: &'static str,
        request: impl Future<Output = Result<T, String>>,
    ) -> Result<T, String> {
        let (sender, replaced) = oneshot::channel();
        // Dropping the previous sender cancels the previous request.
        self.slots().insert((window.to_string(), kind), sender);
        tokio::select! {
            result = request => result,
            _ = replaced => Err(CANCELLED.to_string()),
        }
    }

    pub fn cancel(&self, window: &str, kind: &'static str) {
        self.slots().remove(&(window.to_string(), kind));
    }

    fn slots(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<(String, &'static str), oneshot::Sender<()>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
