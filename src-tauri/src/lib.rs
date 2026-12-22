use tauri::{ActivationPolicy, App, Manager};
use tauri_plugin_autostart::MacosLauncher;

mod accessibility;
mod api;
mod changes;
mod clipboard;
mod history;
mod paste;
mod preview;
mod settings;
mod shortcut;
mod sidecar;
mod tray;
mod visibility;
mod windows;

pub fn run() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(shortcut::plugin())
        .manage(api::LatestRequests::default())
        .manage(shortcut::ShortcutKeys::default())
        .manage(sidecar::ApiProcess::default())
        .manage(visibility::Session::default())
        .on_window_event(windows::on_event)
        .invoke_handler(tauri::generate_handler![
            accessibility::is_accessibility_allowed,
            accessibility::open_accessibility_settings,
            clipboard::write_to_clipboard,
            history::cancel_preview,
            history::copy_item,
            history::delete_all_items,
            history::edit_item,
            history::export_items,
            history::get_data_dir,
            history::get_history,
            history::get_item_text,
            history::get_preview_content,
            history::get_stats,
            history::import_items,
            history::paste_item,
            history::set_data_dir,
            preview::hide_preview,
            preview::open_in_dashboard,
            preview::preview_item,
            preview::set_editing,
            settings::add_cli_to_path,
            settings::complete_welcome,
            settings::get_settings,
            settings::is_open_at_login,
            settings::open_data_dir,
            settings::set_accent_color,
            settings::set_open_at_login,
            shortcut::set_shortcut,
            shortcut::set_shortcut_active,
            sidecar::restart_api,
            visibility::hide_app,
            visibility::pointer_left,
            windows::open_settings,
        ])
        .setup(setup)
        .run(tauri::generate_context!());
    if let Err(e) = result {
        eprintln!("Clippy could not run: {e}");
        std::process::exit(1);
    }
}

fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    app.set_activation_policy(ActivationPolicy::Accessory);
    for window in app.webview_windows().values() {
        windows::add_background(window);
    }
    tray::setup(app)?;

    let app = app.handle();
    sidecar::start_api(app.clone());
    changes::start(app.clone());
    tauri::async_runtime::spawn(sidecar::start_watcher());
    accessibility::request_if_needed(app);
    settings::refresh_open_at_login(app);

    // Another app may already use the shortcut. The settings still work then.
    if let Err(e) = shortcut::register(app) {
        eprintln!("{e}");
    }
    if !settings::load(app)?.welcome_shown {
        windows::open_dialog(app, "welcome")?;
    }
    Ok(())
}
