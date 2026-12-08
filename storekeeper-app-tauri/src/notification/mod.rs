//! OS notifications for resource thresholds and rejected credentials.
//!
//! The resource checker runs on a 60-second timer, reads cached resources from
//! state, and notifies when resources are approaching full or have been full.
//! The refresh paths send credential-rejection notifications.

mod checker;
mod message_builder;
mod resource_extractor;
mod tracker;

use self::resource_extractor::ResourceInfo;
use crate::state::AppState;
use jiff::Timestamp;
pub(crate) use message_builder::build_notification_body;
pub(crate) use message_builder::game_display_name;
pub(crate) use message_builder::resource_display_name;
pub(crate) use resource_extractor::extract_resource_info;
use storekeeper_core::GameId;
use storekeeper_core::GamesConfig;
use storekeeper_core::ResourceNotificationConfig;
use tauri::AppHandle;
use tauri::Manager;
use tokio_util::sync::CancellationToken;
pub(crate) use tracker::NotificationTracker;
use tracker::NotifyAction;

/// Resolves a resource JSON object into its notification config and extracted
/// timing info, returning `None` if the resource is missing fields, has no
/// config, or notifications are disabled.
fn resolve_notifiable_resource<'a>(
    resource_obj: &'a serde_json::Value,
    games_config: &'a GamesConfig,
    game_id: GameId,
) -> Option<(&'a str, &'a ResourceNotificationConfig, ResourceInfo)> {
    let type_tag = resource_obj
        .get("type")
        .and_then(serde_json::Value::as_str)?;
    let config = games_config.notification_config(game_id, type_tag)?;
    if !config.enabled {
        return None;
    }
    let data = resource_obj.get("data")?;
    let resource_info = extract_resource_info(type_tag, data)?;
    Some((type_tag, config, resource_info))
}

/// Starts the background notification checker.
///
/// Runs every 60 seconds, checking cached resources against per-game
/// notification thresholds. Does not make API calls - reads state only.
pub(crate) fn start_notification_checker(app_handle: AppHandle, cancel_token: CancellationToken) {
    tauri::async_runtime::spawn(async move {
        tracing::info!("Starting notification checker task");

        loop {
            tokio::select! {
                () = cancel_token.cancelled() => {
                    tracing::info!("Notification checker cancelled");
                    break;
                }
                () = tokio::time::sleep(std::time::Duration::from_mins(1)) => {
                    check_and_notify(&app_handle).await;
                }
            }
        }
    });
}

/// Sends one notification per game whose credentials the provider just
/// rejected.
pub(crate) fn notify_credentials_rejected(app_handle: &AppHandle, game_ids: &[GameId]) {
    for &game_id in game_ids {
        checker::send_credentials_rejected_notification(app_handle, game_id);
    }
}

/// Checks all cached resources against notification thresholds.
pub(crate) async fn check_and_notify(app_handle: &AppHandle) {
    let state = app_handle.state::<AppState>();
    let now = Timestamp::now();
    let resources = state.get_resources().await;

    // Snapshot configs so the checker loop does not hold state locks while
    // formatting/sending.
    let games_config = {
        let inner = state.inner.read().await;
        inner.config.games.clone()
    };

    // Resolve notifiable resources without holding a lock.
    let mut candidates = Vec::new();
    for (game_id, resources_json) in &resources.games {
        if !games_config.has_notification_configs(*game_id) {
            continue;
        }
        let Some(resource_array) = resources_json.as_array() else {
            continue;
        };
        for resource_obj in resource_array {
            let Some((type_tag, config, resource_info)) =
                resolve_notifiable_resource(resource_obj, &games_config, *game_id)
            else {
                continue;
            };
            candidates.push((*game_id, type_tag, config, resource_info));
        }
    }

    // Batch the should_notify checks under one write lock.
    let mut to_notify = Vec::new();
    {
        let mut inner = state.inner.write().await;
        for (i, (game_id, type_tag, config, resource_info)) in candidates.iter().enumerate() {
            if let NotifyAction::Notify(key) = inner.notification_tracker.should_notify(
                *game_id,
                type_tag,
                config,
                resource_info,
                now,
            ) {
                to_notify.push((key, i));
            }
        }
    }

    // Send with no lock held; the OS call can block.
    let mut sent_keys = Vec::new();
    for (key, i) in to_notify {
        let Some(&(game_id, type_tag, _, ref resource_info)) = candidates.get(i) else {
            continue;
        };
        if checker::send_resource_notification(app_handle, game_id, type_tag, resource_info, now) {
            sent_keys.push(key);
        }
    }

    // Record the sends under one write lock.
    if !sent_keys.is_empty() {
        let mut inner = state.inner.write().await;
        for key in sent_keys {
            inner.notification_tracker.record(key, now);
        }
    }
}
