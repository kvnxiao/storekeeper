//! Single-resource notification check and OS notification send logic.

use super::message_builder::build_notification_body;
use super::message_builder::game_display_name;
use super::message_builder::resource_display_name;
use super::resource_extractor::ResourceInfo;
use crate::i18n;
use jiff::Timestamp;
use storekeeper_core::ApiProvider;
use storekeeper_core::GameId;
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

/// Sends a notification that the provider rejected a game's credentials.
pub(crate) fn send_credentials_rejected_notification(app_handle: &AppHandle, game_id: GameId) {
    let title = game_display_name(game_id);
    let body = i18n::t(match game_id.api_provider() {
        ApiProvider::HoYoLab => "notification_hoyolab_credentials_rejected",
        ApiProvider::Kuro => "notification_kuro_credentials_rejected",
    });

    tracing::info!(
        game = title.as_str(),
        "Sending credential rejection notification"
    );

    show(app_handle, &title, &body);
}

/// Sends a notification for a single resource.
///
/// Returns `true` if the notification was sent successfully.
pub(crate) fn send_resource_notification(
    app_handle: &AppHandle,
    game_id: GameId,
    resource_type: &str,
    info: &ResourceInfo,
    now: Timestamp,
) -> bool {
    let game_name = game_display_name(game_id);
    let resource_name = resource_display_name(resource_type);

    let body = build_notification_body(info, now);

    let title = i18n::t_args(
        "notification_title",
        &[
            ("game_name", i18n::Value::from(game_name.as_str())),
            ("resource_name", i18n::Value::from(resource_name.as_str())),
        ],
    );

    tracing::info!(
        game = game_name.as_str(),
        resource = resource_type,
        body = %body,
        "Sending resource notification"
    );

    show(app_handle, &title, &body)
}

/// Shows an OS notification and returns whether the OS accepted it.
fn show(app_handle: &AppHandle, title: &str, body: &str) -> bool {
    match app_handle
        .notification()
        .builder()
        .title(title)
        .body(body)
        .show()
    {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!(error = %e, "Failed to send notification");
            false
        }
    }
}
