//! Background polling for periodic resource updates.

use crate::events::AppEvent;
use crate::notification;
use crate::state::AllResources;
use crate::state::AppState;
use crate::state::RefreshOutcome;
use jiff::Timestamp;
use std::collections::HashSet;
use std::time::Duration;
use storekeeper_core::GameId;
use tauri::AppHandle;
use tauri::Emitter;
use tauri::Manager;
use tokio::sync::watch;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

/// A refresh was already in progress when the request arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RefreshInProgress;

impl std::fmt::Display for RefreshInProgress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a refresh is already in progress")
    }
}

impl std::error::Error for RefreshInProgress {}

/// RAII guard that resets the refresh-in-progress flag on drop.
struct RefreshGuard<'a> {
    state: &'a AppState,
}

impl Drop for RefreshGuard<'_> {
    fn drop(&mut self) {
        self.state.finish_refresh();
    }
}

/// Tries to acquire the refresh slot, returning a guard on success.
fn try_acquire_refresh(state: &AppState) -> Option<RefreshGuard<'_>> {
    if state.try_start_refresh() {
        Some(RefreshGuard { state })
    } else {
        None
    }
}

/// Starts the background polling task.
///
/// This spawns a tokio task that periodically fetches resources from all
/// configured game APIs and emits update events to the frontend.
pub(crate) fn start_polling(app_handle: AppHandle, cancel_token: CancellationToken) {
    tauri::async_runtime::spawn(async move {
        let poll_interval_secs = app_handle.state::<AppState>().subscribe_poll_interval();
        let initial_secs = *poll_interval_secs.borrow();

        tracing::info!(
            poll_interval_secs = initial_secs,
            "Starting background polling task"
        );

        tokio::time::sleep(Duration::from_secs(2)).await;

        tracing::debug!("Performing initial resource fetch");
        try_refresh(&app_handle).await;

        run_poll_loop(poll_interval_secs, &cancel_token, || {
            try_refresh(&app_handle)
        })
        .await;
    });
}

/// Calls `refresh` once per poll interval until `cancel_token` is cancelled.
///
/// Each interval runs from the end of the previous refresh. A changed interval
/// reschedules the pending poll from that same point, so an interval shorter
/// than the time already elapsed polls immediately.
async fn run_poll_loop<F, Fut>(
    mut poll_interval_secs: watch::Receiver<u64>,
    cancel_token: &CancellationToken,
    mut refresh: F,
) where
    F: FnMut() -> Fut,
    Fut: Future<Output = ()>,
{
    let mut last_poll = Instant::now();

    loop {
        let interval = Duration::from_secs(*poll_interval_secs.borrow_and_update());
        let wait = interval.saturating_sub(last_poll.elapsed());

        tokio::select! {
            () = cancel_token.cancelled() => {
                tracing::info!("Background polling cancelled");
                break;
            }
            () = tokio::time::sleep(wait) => {
                tracing::debug!("Scheduled poll triggered");
                refresh().await;
                last_poll = Instant::now();
            }
            changed = poll_interval_secs.changed() => {
                if changed.is_err() {
                    tracing::warn!("Poll interval sender dropped, stopping background polling");
                    break;
                }
                tracing::info!(
                    poll_interval_secs = *poll_interval_secs.borrow(),
                    "Poll interval changed, rescheduling the next poll"
                );
            }
        }
    }
}

/// Attempts a refresh, skipping if already refreshing or no clients configured.
async fn try_refresh(app_handle: &AppHandle) {
    let state = app_handle.state::<AppState>();

    let Some(_refresh_guard) = try_acquire_refresh(&state) else {
        tracing::debug!("Skipping poll - refresh already in progress");
        return;
    };

    if !state.has_clients().await {
        tracing::debug!("Skipping poll - no game clients configured");
        return;
    }

    do_refresh(app_handle).await;
}

/// Core refresh logic shared by polling and manual refresh.
///
/// Fetches resources from all game clients, updates state, emits events,
/// and checks notification thresholds. Returns the fetched resources.
///
/// Announces itself so the UI disables its refresh control for the whole fetch,
/// including the polls it did not start.
async fn do_refresh(app_handle: &AppHandle) -> AllResources {
    let state = app_handle.state::<AppState>();

    if let Err(e) = app_handle.emit(AppEvent::RefreshStarted.as_str(), ()) {
        tracing::warn!(error = %e, "Failed to emit RefreshStarted event");
    }

    tracing::debug!("Fetching resources from all game clients");

    let RefreshOutcome {
        resources,
        newly_rejected,
    } = state.refresh_all_resources(app_handle).await;
    notification::notify_credentials_rejected(app_handle, &newly_rejected);

    if let Err(e) = app_handle.emit(AppEvent::ResourcesUpdated.as_str(), &resources) {
        tracing::warn!(error = %e, "Failed to emit ResourcesUpdated event");
    }

    if state.refill_missing_daily_reward_status().await
        && let Err(e) = app_handle.emit(AppEvent::DailyRewardStatusUpdated.as_str(), ())
    {
        tracing::warn!(error = %e, "Failed to emit DailyRewardStatusUpdated event");
    }

    notification::check_and_notify(app_handle).await;

    resources
}

/// Manually triggers a resource refresh.
///
/// This is called by the refresh command and tray menu action. When a refresh
/// is already running, returns the cached resources; the running refresh
/// emits the fresh ones when it finishes.
pub(crate) async fn refresh_now(app_handle: &AppHandle) -> AllResources {
    tracing::info!("Manual refresh requested");
    let state = app_handle.state::<AppState>();

    let Some(_refresh_guard) = try_acquire_refresh(&state) else {
        tracing::debug!("Refresh already in progress, returning cached resources");
        return state.get_resources().await;
    };

    if !state.has_clients().await {
        tracing::debug!("No game clients configured, returning empty resources");
        let mut resources = state.get_resources().await;
        resources.last_updated = Some(Timestamp::now());
        return resources;
    }

    let resources = do_refresh(app_handle).await;

    tracing::info!("Manual refresh completed");

    resources
}

/// Refreshes resources and daily reward status for a specific set of games.
///
/// Records the fetched results in the cached state the same way a full
/// refresh does, including fetch status and credential-rejection streaks, but
/// fetches only the given games. This is used by the config reload path to
/// only fetch games whose configuration actually changed.
pub(crate) async fn refresh_games(
    app_handle: &AppHandle,
    game_ids: &HashSet<GameId>,
) -> Result<AllResources, RefreshInProgress> {
    tracing::info!(games = ?game_ids, "Selective refresh requested");
    let state = app_handle.state::<AppState>();

    let Some(_refresh_guard) = try_acquire_refresh(&state) else {
        tracing::debug!("Refresh already in progress, skipping selective refresh");
        return Err(RefreshInProgress);
    };

    if let Err(e) = app_handle.emit(AppEvent::RefreshStarted.as_str(), ()) {
        tracing::warn!(error = %e, "Failed to emit RefreshStarted event");
    }

    let RefreshOutcome {
        resources,
        newly_rejected,
    } = state
        .refresh_resources_for_games(game_ids, app_handle)
        .await;
    notification::notify_credentials_rejected(app_handle, &newly_rejected);
    let new_daily_status = state.fetch_daily_reward_status_for_games(game_ids).await;

    let mut daily_status = state.get_daily_reward_status().await;
    for (game_id, data) in new_daily_status {
        daily_status.games.insert(game_id, data);
    }
    daily_status.last_checked = Some(Timestamp::now());
    state.set_daily_reward_status(daily_status).await;

    if let Err(e) = app_handle.emit(AppEvent::ResourcesUpdated.as_str(), &resources) {
        tracing::warn!(error = %e, "Failed to emit ResourcesUpdated event");
    }
    notification::check_and_notify(app_handle).await;

    tracing::info!("Selective refresh completed");
    Ok(resources)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc;
    use tokio::task::JoinHandle;

    struct Poller {
        interval_secs: watch::Sender<u64>,
        polls: mpsc::Receiver<Instant>,
        cancel_token: CancellationToken,
        task: JoinHandle<()>,
    }

    async fn record_polls(
        interval_secs: watch::Receiver<u64>,
        cancel_token: CancellationToken,
        polled_tx: mpsc::Sender<Instant>,
    ) {
        run_poll_loop(interval_secs, &cancel_token, move || {
            send_poll_time(polled_tx.clone())
        })
        .await;
    }

    async fn send_poll_time(polled_tx: mpsc::Sender<Instant>) {
        polled_tx
            .send(Instant::now())
            .await
            .expect("the test receives every poll");
    }

    impl Poller {
        fn spawn(interval_secs: u64) -> Self {
            let (interval_tx, interval_rx) = watch::channel(interval_secs);
            let (polled_tx, polls) = mpsc::channel(4);
            let cancel_token = CancellationToken::new();
            let task = tokio::spawn(record_polls(interval_rx, cancel_token.clone(), polled_tx));
            Self {
                interval_secs: interval_tx,
                polls,
                cancel_token,
                task,
            }
        }

        async fn next_poll(&mut self) -> Instant {
            self.polls.recv().await.expect("the poller keeps polling")
        }

        async fn stop(self) {
            self.cancel_token.cancel();
            self.task.await.expect("the poller stops without panicking");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_changed_interval_reschedules_the_next_poll() {
        let mut poller = Poller::spawn(300);
        let first = poller.next_poll().await;

        poller
            .interval_secs
            .send(60)
            .expect("the poller holds a receiver");
        let second = poller.next_poll().await;

        assert_eq!(second.duration_since(first), Duration::from_secs(60));
        poller.stop().await;
    }

    #[tokio::test(start_paused = true)]
    async fn an_interval_shorter_than_the_elapsed_time_polls_immediately() {
        let mut poller = Poller::spawn(300);
        let first = poller.next_poll().await;

        tokio::time::sleep(Duration::from_secs(100)).await;
        poller
            .interval_secs
            .send(30)
            .expect("the poller holds a receiver");
        let second = poller.next_poll().await;

        assert_eq!(second.duration_since(first), Duration::from_secs(100));
        poller.stop().await;
    }

    #[tokio::test(start_paused = true)]
    async fn dropping_the_interval_sender_stops_polling() {
        let Poller {
            interval_secs,
            task,
            ..
        } = Poller::spawn(300);

        drop(interval_secs);

        tokio::time::timeout(Duration::from_secs(1), task)
            .await
            .expect("the poller stops before its first poll")
            .expect("the poller stops without panicking");
    }
}
