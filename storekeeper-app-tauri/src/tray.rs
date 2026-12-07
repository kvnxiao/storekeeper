//! System tray setup and event handling.

use crate::i18n;
use crate::window::MAIN_WINDOW_LABEL;
use anyhow::Context;
use anyhow::Result;
use tauri::App;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WebviewWindow;
use tauri::menu::Menu;
use tauri::menu::MenuItem;
use tauri::tray::MouseButton;
use tauri::tray::MouseButtonState;
use tauri::tray::TrayIconEvent;
use tokio_util::sync::CancellationToken;

/// Builds (or rebuilds) the tray menu with localized strings.
///
/// Can be called at startup and again after locale changes.
///
/// # Errors
///
/// Returns an error if the menu items or menu cannot be created,
/// or if the tray icon is not found.
pub(crate) fn build_tray_menu(app: &AppHandle) -> Result<()> {
    let refresh_label = i18n::t("tray_refresh_now");
    let open_config_label = i18n::t("tray_open_config_folder");
    let quit_label = i18n::t("tray_quit");

    let refresh = MenuItem::with_id(app, "refresh", &refresh_label, true, None::<&str>)
        .context("failed to create 'Refresh Now' menu item")?;
    let open_config = MenuItem::with_id(app, "open_config", &open_config_label, true, None::<&str>)
        .context("failed to create 'Open Config Folder' menu item")?;
    let quit = MenuItem::with_id(app, "quit", &quit_label, true, None::<&str>)
        .context("failed to create 'Quit' menu item")?;

    let menu = Menu::with_items(app, &[&refresh, &open_config, &quit])
        .context("failed to create tray menu")?;

    let tray = app
        .tray_by_id("main")
        .context("tray icon 'main' not found, ensure it's defined in tauri.conf.json")?;

    tray.set_menu(Some(menu))
        .context("failed to set tray menu")?;

    Ok(())
}

/// Sets up the system tray icon and menu.
///
/// # Errors
///
/// Returns an error if the tray icon or menu cannot be created.
pub(crate) fn setup_tray(app: &App) -> Result<()> {
    build_tray_menu(app.handle())?;

    let tray = app
        .tray_by_id("main")
        .context("tray icon 'main' not found, ensure it's defined in tauri.conf.json")?;

    tray.on_menu_event(|app, event| handle_menu_event(app, event.id.as_ref()));
    tray.on_tray_icon_event(|tray, event| handle_tray_icon_event(tray.app_handle(), &event));

    Ok(())
}

fn handle_menu_event(app: &AppHandle, id: &str) {
    match id {
        "refresh" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = crate::polling::refresh_now(&app).await {
                    tracing::error!("Refresh failed: {e}");
                }
            });
        }
        "open_config" => {
            if let Err(e) = crate::commands::open_config_folder() {
                tracing::error!("Failed to open config folder: {e}");
            }
        }
        "quit" => {
            tracing::info!("Quit requested from tray menu");

            // Background tasks must be cancelled before the exit call.
            if let Some(cancel_token) = app.try_state::<CancellationToken>() {
                cancel_token.cancel();
            }

            app.exit(0);
        }
        _ => {}
    }
}

fn handle_tray_icon_event(app: &AppHandle, event: &TrayIconEvent) {
    match event {
        TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } => toggle_main_window(app),
        TrayIconEvent::DoubleClick {
            button: MouseButton::Left,
            ..
        } => {
            if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
                show_and_focus(&window);
            }
        }
        _ => {}
    }
}

fn toggle_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        if let Err(e) = window.hide() {
            tracing::debug!(error = %e, "Failed to hide window");
        }
    } else {
        show_and_focus(&window);
    }
}

fn show_and_focus(window: &WebviewWindow) {
    if let Err(e) = window.show() {
        tracing::debug!(error = %e, "Failed to show window");
    }
    if let Err(e) = window.set_focus() {
        tracing::debug!(error = %e, "Failed to focus window");
    }
}
