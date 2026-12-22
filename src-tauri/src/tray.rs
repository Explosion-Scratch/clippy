//! The menu bar icon with the most recent items.

use crate::{api, history, visibility, windows};
use serde_json::Value;
use std::sync::{Mutex, PoisonError};
use tauri::menu::{MenuBuilder, MenuEvent, MenuItem, MenuItemBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{App, AppHandle, Manager, Wry};
use tauri_plugin_opener::OpenerExt;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const RECENT_ITEMS: usize = 10;
const MAX_TITLE_CHARS: usize = 40;

pub struct Tray {
    recent: Vec<MenuItem<Wry>>,
    stats: MenuItem<Wry>,
    /// Ids of the items in the menu, in the same order.
    ids: Mutex<Vec<String>>,
}

pub fn setup(app: &App) -> tauri::Result<()> {
    let recent = (0..RECENT_ITEMS)
        .map(|index| {
            MenuItemBuilder::with_id(format!("clip_{index}"), "")
                .accelerator(format!("CmdOrCtrl+{}", (index + 1) % 10))
                .enabled(false)
                .build(app)
        })
        .collect::<tauri::Result<Vec<_>>>()?;
    let stats = MenuItemBuilder::with_id("stats", format!("Clippy {VERSION}"))
        .enabled(false)
        .build(app)?;
    let action = |id: &str, title: &str, accelerator: &str| {
        MenuItemBuilder::with_id(id, title)
            .accelerator(accelerator)
            .build(app)
    };

    let mut menu = MenuBuilder::new(app);
    for item in &recent {
        menu = menu.item(item);
    }
    let menu = menu
        .separator()
        .item(&stats)
        .item(&action("show", "Show Clippy", "CmdOrCtrl+Return")?)
        .item(&action(
            "dashboard",
            "Open Dashboard",
            "CmdOrCtrl+Shift+Return",
        )?)
        .item(&action("settings", "Settings…", "CmdOrCtrl+,")?)
        .separator()
        .item(&action("quit", "Quit Clippy", "CmdOrCtrl+Q")?)
        .build()?;

    let mut icon = TrayIconBuilder::new()
        .menu(&menu)
        .on_menu_event(on_menu_event);
    if let Some(image) = app.default_window_icon() {
        icon = icon.icon(image.clone());
    }
    icon.build(app)?;
    app.manage(Tray {
        recent,
        stats,
        ids: Mutex::default(),
    });
    Ok(())
}

pub fn show_disconnected(app: &AppHandle) {
    let tray = app.state::<Tray>();
    let _ = tray
        .stats
        .set_text(format!("Clippy {VERSION} · not connected"));
    for item in &tray.recent {
        let _ = item.set_enabled(false);
    }
}

pub async fn refresh(app: &AppHandle) {
    let request = api::get("/items").query(&[
        ("count", RECENT_ITEMS.to_string()),
        ("compact", "true".into()),
    ]);
    let (stats, items) = tokio::join!(api::json(api::get("/stats")), api::json(request));
    let tray = app.state::<Tray>();
    if let Ok(stats) = stats {
        let count = stats["totalItems"].as_u64().unwrap_or(0);
        let size = format_size(stats["totalSize"].as_u64().unwrap_or(0));
        let _ = tray
            .stats
            .set_text(format!("Clippy {VERSION} · {count} items · {size}"));
    }
    let Ok(Value::Array(items)) = items else {
        return;
    };
    for (index, menu_item) in tray.recent.iter().enumerate() {
        let title = items
            .get(index)
            .map(|item| title(item["summary"].as_str().unwrap_or_default()));
        let _ = menu_item.set_enabled(title.is_some());
        let _ = menu_item.set_text(title.unwrap_or_default());
    }
    *tray.ids.lock().unwrap_or_else(PoisonError::into_inner) = items
        .iter()
        .filter_map(|item| item["id"].as_str().map(str::to_string))
        .collect();
}

/// One short line. In menu titles, `&` marks a shortcut unless it is doubled.
fn title(summary: &str) -> String {
    let line = summary
        .split_whitespace()
        .take(MAX_TITLE_CHARS)
        .collect::<Vec<_>>()
        .join(" ");
    let mut title: String = line.chars().take(MAX_TITLE_CHARS).collect();
    if title.len() < line.len() {
        title.push('…');
    }
    title.replace('&', "&&")
}

fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let bytes = bytes as f64;
    if bytes < KB * KB {
        format!("{:.0} KB", bytes / KB)
    } else if bytes < KB * KB * KB {
        format!("{:.1} MB", bytes / (KB * KB))
    } else {
        format!("{:.1} GB", bytes / (KB * KB * KB))
    }
}

fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    let result = match event.id().as_ref() {
        "show" => visibility::show(app),
        "dashboard" => app
            .opener()
            .open_url(api::dashboard_url(None), None::<&str>)
            .map_err(|e| e.to_string()),
        "settings" => windows::open_dialog(app, "settings"),
        "quit" => {
            app.exit(0);
            Ok(())
        }
        id => {
            if let Some(index) = id
                .strip_prefix("clip_")
                .and_then(|index| index.parse().ok())
            {
                paste_recent(app, index);
            }
            Ok(())
        }
    };
    if let Err(e) = result {
        eprintln!("Failed to handle a menu item: {e}");
    }
}

fn paste_recent(app: &AppHandle, index: usize) {
    let tray = app.state::<Tray>();
    let ids = tray.ids.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(id) = ids.get(index).cloned() else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = history::paste_item(app, id, false).await {
            eprintln!("Failed to paste from the menu: {e}");
        }
    });
}
