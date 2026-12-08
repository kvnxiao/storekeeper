//! Application state management.

use crate::clients::create_daily_reward_registry;
use crate::clients::create_registry;
use crate::daily_reward_registry::DailyRewardRegistry;
use crate::fetch_status::GameFetchStatus;
use crate::notification::NotificationTracker;
use crate::registry::FetchResults;
use crate::registry::GameClientRegistry;
use jiff::Timestamp;
use serde::Deserialize;
use serde::Serialize;
use std::collections::HashMap;
use std::collections::HashSet;
use std::collections::hash_map::Entry;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use storekeeper_core::AppConfig;
use storekeeper_core::ClaimTime;
use storekeeper_core::FailureKind;
use storekeeper_core::GameId;
use storekeeper_core::SecretsConfig;
use storekeeper_core::ensure_configs_exist;
use tokio::sync::Notify;
use tokio::sync::RwLock;
use tokio::sync::watch;

/// All resources from all games.
///
/// Resources are stored as a map from game ID to JSON value, allowing
/// for dynamic game support without explicit per-game fields.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AllResources {
    /// Resources keyed by game ID.
    ///
    /// Each value is a JSON array of the game's resource types.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub games: HashMap<GameId, serde_json::Value>,

    /// Latest fetch outcome keyed by game ID.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub status: HashMap<GameId, GameFetchStatus>,

    /// Last update timestamp.
    pub last_updated: Option<Timestamp>,
}

/// Cached resources after a refresh, and the games it found newly rejected.
pub(crate) struct RefreshOutcome {
    pub resources: AllResources,
    /// Games whose credentials this refresh rejected outside a rejection
    /// streak.
    pub newly_rejected: Vec<GameId>,
}

/// All daily reward status from all games.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AllDailyRewardStatus {
    /// Reward status keyed by game ID.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub games: HashMap<GameId, serde_json::Value>,

    /// Last check timestamp.
    pub last_checked: Option<Timestamp>,
}

/// Records one refresh's fetch results in the cached resources.
///
/// - A success replaces the game's values and records the success time.
/// - A failure keeps the game's last known values, so one failing provider does
///   not blank its cards, and records the failure.
/// - A game that is not configured is dropped instead of lingering as a
///   resource nothing refreshes.
fn record_fetch_results(
    resources: &mut AllResources,
    results: FetchResults,
    configured: &HashSet<GameId>,
    now: Timestamp,
) {
    resources
        .games
        .retain(|game_id, _| configured.contains(game_id));
    resources
        .status
        .retain(|game_id, _| configured.contains(game_id));
    resources.last_updated = Some(now);

    for (game_id, result) in results {
        if !configured.contains(&game_id) {
            continue;
        }
        let status = resources.status.entry(game_id).or_default();
        match result {
            Ok(data) => {
                resources.games.insert(game_id, data);
                status.last_success = Some(now);
                status.last_error = None;
            }
            Err(failure) => status.last_error = Some(failure),
        }
    }
}

/// Updates each game's credential-rejection streak from one refresh's results.
///
/// - A success ends the game's streak.
/// - A credential rejection starts a streak unless one is running.
/// - Any other failure leaves the streak unchanged.
/// - A game that is not configured loses its streak.
///
/// Returns the games whose streak this refresh started.
fn update_rejection_streaks(
    rejected_credentials: &mut HashSet<GameId>,
    results: &FetchResults,
    configured: &HashSet<GameId>,
) -> Vec<GameId> {
    rejected_credentials.retain(|game_id| configured.contains(game_id));

    let mut started = Vec::new();
    for (&game_id, result) in results {
        match result {
            Ok(_) => {
                rejected_credentials.remove(&game_id);
            }
            Err(failure) if failure.kind == FailureKind::CredentialsRejected => {
                if configured.contains(&game_id) && rejected_credentials.insert(game_id) {
                    started.push(game_id);
                }
            }
            Err(_) => {}
        }
    }
    started
}

/// Inner state data protected by `RwLock`.
#[derive(Default)]
pub(crate) struct StateData {
    /// Cached resources from all games.
    pub resources: AllResources,

    /// Registry-based game clients.
    pub registry: Arc<GameClientRegistry>,

    /// Daily reward client registry.
    pub daily_reward_registry: Arc<DailyRewardRegistry>,

    /// Cached daily reward status.
    pub daily_reward_status: AllDailyRewardStatus,

    /// Application configuration.
    pub config: AppConfig,

    /// Secrets configuration (kept in memory for diff detection on reload).
    pub secrets: SecretsConfig,

    /// Notification cooldown tracker.
    pub notification_tracker: NotificationTracker,

    /// Games in a credential-rejection streak. The streak starts at the first
    /// rejection and ends when a fetch succeeds or the game's credentials
    /// change.
    pub rejected_credentials: HashSet<GameId>,
}

/// Application state wrapper.
#[derive(Clone)]
pub(crate) struct AppState {
    /// Inner state protected by async `RwLock`.
    pub inner: Arc<RwLock<StateData>>,
    refreshing: Arc<AtomicBool>,
    /// Notifier to wake the scheduler when config changes.
    scheduler_notify: Arc<Notify>,
    /// Mirrors `config.general.poll_interval_secs`; `apply_config` keeps the
    /// two equal.
    poll_interval_secs: watch::Sender<u64>,
}

impl AppState {
    /// Creates a new application state with default values.
    #[must_use]
    pub(crate) fn new() -> Self {
        let data = StateData::default();
        let poll_interval_secs = watch::Sender::new(data.config.general.poll_interval_secs);
        Self {
            inner: Arc::new(RwLock::new(data)),
            refreshing: Arc::new(AtomicBool::new(false)),
            scheduler_notify: Arc::new(Notify::new()),
            poll_interval_secs,
        }
    }

    /// Creates a new application state with initialized clients from config.
    ///
    /// Attempts to load configuration and secrets files. If they don't exist,
    /// creates default config files first, then loads them.
    #[must_use]
    pub(crate) fn with_config() -> Self {
        if let Err(e) = ensure_configs_exist() {
            tracing::warn!("Failed to ensure config files exist: {e}");
        }

        let config = AppConfig::load().unwrap_or_else(|e| {
            tracing::warn!("Failed to load config, using defaults: {e}");
            AppConfig::default()
        });
        let secrets = SecretsConfig::load().unwrap_or_else(|e| {
            tracing::warn!("Failed to load secrets, using defaults: {e}");
            SecretsConfig::default()
        });

        let registry = create_registry(&config, &secrets);
        let daily_reward_registry = create_daily_reward_registry(&config, &secrets);
        let poll_interval_secs = watch::Sender::new(config.general.poll_interval_secs);

        Self {
            inner: Arc::new(RwLock::new(StateData {
                resources: AllResources::default(),
                registry: Arc::new(registry),
                daily_reward_registry: Arc::new(daily_reward_registry),
                daily_reward_status: AllDailyRewardStatus::default(),
                config,
                secrets,
                notification_tracker: NotificationTracker::default(),
                rejected_credentials: HashSet::new(),
            })),
            refreshing: Arc::new(AtomicBool::new(false)),
            scheduler_notify: Arc::new(Notify::new()),
            poll_interval_secs,
        }
    }

    /// Gets a clone of the current resources.
    pub(crate) async fn get_resources(&self) -> AllResources {
        let state = self.inner.read().await;
        state.resources.clone()
    }

    /// Attempts to mark refresh as started.
    ///
    /// Returns `true` if this call acquired the refresh slot.
    #[must_use]
    pub(crate) fn try_start_refresh(&self) -> bool {
        self.refreshing
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    /// Marks refresh as finished.
    pub(crate) fn finish_refresh(&self) {
        self.refreshing.store(false, Ordering::Release);
    }

    /// Wakes the scheduler to re-evaluate config (e.g. after auto-claim
    /// changes).
    pub(crate) fn wake_scheduler(&self) {
        self.scheduler_notify.notify_one();
    }

    /// Returns the scheduler notify handle for use in the scheduler task.
    #[must_use]
    pub(crate) fn scheduler_notify(&self) -> Arc<Notify> {
        Arc::clone(&self.scheduler_notify)
    }

    /// Fetches every configured game client and records the results in the
    /// cached resources.
    ///
    /// Emits per-game update events via the app handle as each game completes.
    pub(crate) async fn refresh_all_resources(
        &self,
        app_handle: &tauri::AppHandle,
    ) -> RefreshOutcome {
        let registry = self.registry().await;
        let results = registry.fetch_all(app_handle).await;
        self.record_fetch_results(&registry, results).await
    }

    /// Fetches a subset of configured game clients and records the results in
    /// the cached resources.
    pub(crate) async fn refresh_resources_for_games(
        &self,
        game_ids: &HashSet<GameId>,
        app_handle: &tauri::AppHandle,
    ) -> RefreshOutcome {
        let registry = self.registry().await;
        let results = registry.fetch_for_games(game_ids, app_handle).await;
        self.record_fetch_results(&registry, results).await
    }

    async fn registry(&self) -> Arc<GameClientRegistry> {
        Arc::clone(&self.inner.read().await.registry)
    }

    async fn record_fetch_results(
        &self,
        registry: &Arc<GameClientRegistry>,
        results: FetchResults,
    ) -> RefreshOutcome {
        let mut guard = self.inner.write().await;
        let state = &mut *guard;
        let configured = state.registry.game_ids();
        // If a settings save replaced the registry during the fetch, these
        // results used the previous credentials and must not start or end a
        // rejection streak.
        let newly_rejected = if Arc::ptr_eq(&state.registry, registry) {
            update_rejection_streaks(&mut state.rejected_credentials, &results, &configured)
        } else {
            Vec::new()
        };
        record_fetch_results(&mut state.resources, results, &configured, Timestamp::now());
        RefreshOutcome {
            resources: state.resources.clone(),
            newly_rejected,
        }
    }

    /// Subscribes to the configured poll interval, in seconds.
    #[must_use]
    pub(crate) fn subscribe_poll_interval(&self) -> watch::Receiver<u64> {
        self.poll_interval_secs.subscribe()
    }

    /// Returns whether any game clients are configured.
    pub(crate) async fn has_clients(&self) -> bool {
        let registry = {
            let state = self.inner.read().await;
            Arc::clone(&state.registry)
        };
        registry.has_any()
    }

    /// Gets the cached daily reward status.
    pub(crate) async fn get_daily_reward_status(&self) -> AllDailyRewardStatus {
        let state = self.inner.read().await;
        state.daily_reward_status.clone()
    }

    /// Updates the cached daily reward status.
    pub(crate) async fn set_daily_reward_status(&self, status: AllDailyRewardStatus) {
        let mut state = self.inner.write().await;
        state.daily_reward_status = status;
    }

    /// Fetches daily reward status from all configured games.
    pub(crate) async fn fetch_all_daily_reward_status(&self) -> AllDailyRewardStatus {
        let daily_reward_registry = {
            let state = self.inner.read().await;
            Arc::clone(&state.daily_reward_registry)
        };
        let games = daily_reward_registry.get_all_status().await;
        AllDailyRewardStatus {
            games,
            last_checked: Some(Timestamp::now()),
        }
    }

    /// Re-fetches the games that have a daily-reward client but no cached
    /// status, and merges what comes back into the cache.
    ///
    /// A game drops out of the cache when its fetch fails, and the fetch of
    /// every game only runs at startup, at the daily reset, and after a claim.
    /// Without this, one failed request hides that game's claim badge until the
    /// next of those. Returns whether the cache changed.
    pub(crate) async fn refill_missing_daily_reward_status(&self) -> bool {
        let (daily_reward_registry, missing) = {
            let state = self.inner.read().await;
            let missing: HashSet<GameId> = state
                .daily_reward_registry
                .game_ids()
                .into_iter()
                .filter(|game_id| !state.daily_reward_status.games.contains_key(game_id))
                .collect();
            (Arc::clone(&state.daily_reward_registry), missing)
        };

        if missing.is_empty() {
            return false;
        }

        tracing::debug!(games = ?missing, "Re-fetching daily reward status missing from cache");
        let fetched = daily_reward_registry.get_status_for_games(&missing).await;
        if fetched.is_empty() {
            return false;
        }

        let mut state = self.inner.write().await;
        let cached = &mut state.daily_reward_status.games;
        // A claim can land while the fetch is in flight, so fill only the holes
        // that are still holes rather than overwriting a fresher status.
        let mut filled = false;
        for (game_id, status) in fetched {
            if let Entry::Vacant(slot) = cached.entry(game_id) {
                slot.insert(status);
                filled = true;
            }
        }

        if filled {
            state.daily_reward_status.last_checked = Some(Timestamp::now());
        }
        filled
    }

    /// Claims daily reward for a specific game.
    ///
    /// # Errors
    ///
    /// Returns an error if the game is not configured or the claim fails.
    pub(crate) async fn claim_daily_reward_for_game(
        &self,
        game_id: GameId,
    ) -> anyhow::Result<serde_json::Value> {
        let daily_reward_registry = {
            let state = self.inner.read().await;
            Arc::clone(&state.daily_reward_registry)
        };
        daily_reward_registry.claim_for_game(game_id).await
    }

    /// Gets the daily reward status for a specific game.
    ///
    /// # Errors
    ///
    /// Returns an error if the game is not configured or the fetch fails.
    pub(crate) async fn get_daily_reward_status_for_game(
        &self,
        game_id: GameId,
    ) -> anyhow::Result<serde_json::Value> {
        let daily_reward_registry = {
            let state = self.inner.read().await;
            Arc::clone(&state.daily_reward_registry)
        };
        daily_reward_registry.get_status_for_game(game_id).await
    }

    /// Gets the list of games that have auto-claim enabled.
    ///
    /// Returns a list of `(GameId, Option<ClaimTime>)` pairs.
    pub(crate) async fn get_auto_claim_games(&self) -> Vec<(GameId, Option<ClaimTime>)> {
        let state = self.inner.read().await;
        GameId::all()
            .iter()
            .filter(|id| state.config.games.auto_claim_enabled(**id))
            .map(|id| (*id, state.config.games.auto_claim_time(*id)))
            .collect()
    }

    /// Checks if auto-claim is enabled for a specific game.
    ///
    /// Returns true if auto-claim is enabled in config and the game is
    /// registered in the daily reward registry. Does not check if already
    /// claimed today - that is determined by fetching status from the API.
    pub(crate) async fn should_auto_claim_game(&self, game_id: GameId) -> bool {
        let state = self.inner.read().await;
        state.config.games.auto_claim_enabled(game_id)
            && state.daily_reward_registry.has_game(game_id)
    }

    /// Fetches daily reward status from a subset of configured games.
    pub(crate) async fn fetch_daily_reward_status_for_games(
        &self,
        game_ids: &HashSet<GameId>,
    ) -> HashMap<GameId, serde_json::Value> {
        let daily_reward_registry = {
            let state = self.inner.read().await;
            Arc::clone(&state.daily_reward_registry)
        };
        daily_reward_registry.get_status_for_games(game_ids).await
    }

    /// Applies new config and secrets to state, optionally rebuilding
    /// registries.
    ///
    /// When `rebuild_registries` is true, game client and daily reward
    /// registries are recreated from the new config/secrets. This is only
    /// needed when game-level settings (uid, region, enabled) or
    /// credentials change.
    ///
    /// - Publishes a changed poll interval to `subscribe_poll_interval`
    ///   receivers, which reschedules the polling loop.
    pub(crate) async fn apply_config(
        &self,
        config: AppConfig,
        secrets: SecretsConfig,
        rebuild_registries: bool,
    ) {
        let registries = rebuild_registries.then(|| {
            (
                create_registry(&config, &secrets),
                create_daily_reward_registry(&config, &secrets),
            )
        });
        let poll_interval_secs = config.general.poll_interval_secs;

        let mut state = self.inner.write().await;
        if let Some((registry, daily_reward_registry)) = registries {
            state.registry = Arc::new(registry);
            state.daily_reward_registry = Arc::new(daily_reward_registry);
        }
        state.config = config;
        state.secrets = secrets;

        // Publishing under the write lock orders overlapping saves the same way
        // for the stored config and the published interval.
        self.poll_interval_secs.send_if_modified(|current| {
            let changed = *current != poll_interval_secs;
            *current = poll_interval_secs;
            changed
        });
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetch_status::FetchFailure;

    fn resources(entries: &[(GameId, &str)]) -> HashMap<GameId, serde_json::Value> {
        entries
            .iter()
            .map(|(game_id, marker)| (*game_id, serde_json::json!([{ "type": marker }])))
            .collect()
    }

    fn failure(kind: FailureKind) -> FetchFailure {
        FetchFailure {
            kind,
            message: "fetch failed".to_string(),
            at: Timestamp::UNIX_EPOCH,
        }
    }

    fn cached(entries: &[(GameId, &str)]) -> AllResources {
        AllResources {
            games: resources(entries),
            ..AllResources::default()
        }
    }

    fn record(
        resources: &mut AllResources,
        rejected: &mut HashSet<GameId>,
        results: Vec<(GameId, Result<serde_json::Value, FetchFailure>)>,
    ) -> Vec<GameId> {
        let results: FetchResults = results.into_iter().collect();
        let configured = GameId::all().iter().copied().collect();
        let started = update_rejection_streaks(rejected, &results, &configured);
        record_fetch_results(resources, results, &configured, Timestamp::UNIX_EPOCH);
        started
    }

    #[test]
    fn a_failed_fetch_keeps_the_last_values_and_records_the_failure() {
        let mut resources = cached(&[(GameId::GenshinImpact, "cached")]);

        record(
            &mut resources,
            &mut HashSet::new(),
            vec![(GameId::GenshinImpact, Err(failure(FailureKind::Temporary)))],
        );

        assert_eq!(
            resources.games,
            self::resources(&[(GameId::GenshinImpact, "cached")])
        );
        assert_eq!(
            resources.status[&GameId::GenshinImpact],
            GameFetchStatus {
                last_success: None,
                last_error: Some(failure(FailureKind::Temporary)),
            }
        );
    }

    #[test]
    fn a_successful_fetch_replaces_the_values_and_clears_the_failure() {
        let mut resources = cached(&[(GameId::GenshinImpact, "cached")]);
        let mut rejected = HashSet::new();
        record(
            &mut resources,
            &mut rejected,
            vec![(GameId::GenshinImpact, Err(failure(FailureKind::Temporary)))],
        );

        record(
            &mut resources,
            &mut rejected,
            vec![(
                GameId::GenshinImpact,
                Ok(serde_json::json!([{ "type": "fresh" }])),
            )],
        );

        assert_eq!(
            resources.games,
            self::resources(&[(GameId::GenshinImpact, "fresh")])
        );
        assert_eq!(
            resources.status[&GameId::GenshinImpact],
            GameFetchStatus {
                last_success: Some(Timestamp::UNIX_EPOCH),
                last_error: None,
            }
        );
        assert_eq!(resources.last_updated, Some(Timestamp::UNIX_EPOCH));
    }

    #[test]
    fn a_game_that_is_no_longer_configured_is_dropped() {
        let mut resources = cached(&[
            (GameId::GenshinImpact, "cached"),
            (GameId::HonkaiStarRail, "cached"),
        ]);
        resources
            .status
            .insert(GameId::HonkaiStarRail, GameFetchStatus::default());
        let mut rejected = HashSet::from([GameId::HonkaiStarRail]);

        let configured = HashSet::from([GameId::GenshinImpact]);
        let results = HashMap::from([(
            GameId::HonkaiStarRail,
            Err(failure(FailureKind::CredentialsRejected)),
        )]);

        let started = update_rejection_streaks(&mut rejected, &results, &configured);
        record_fetch_results(&mut resources, results, &configured, Timestamp::UNIX_EPOCH);

        assert_eq!(
            resources.games,
            self::resources(&[(GameId::GenshinImpact, "cached")])
        );
        assert!(resources.status.is_empty());
        assert!(rejected.is_empty());
        assert_eq!(started, Vec::<GameId>::new());
    }

    #[test]
    fn a_rejection_is_reported_once_per_streak() {
        let mut resources = AllResources::default();
        let mut rejected = HashSet::new();
        let rejection = || {
            vec![(
                GameId::WutheringWaves,
                Err(failure(FailureKind::CredentialsRejected)),
            )]
        };

        let first = record(&mut resources, &mut rejected, rejection());
        let temporary = record(
            &mut resources,
            &mut rejected,
            vec![(GameId::WutheringWaves, Err(failure(FailureKind::Temporary)))],
        );
        let repeated = record(&mut resources, &mut rejected, rejection());

        assert_eq!(first, vec![GameId::WutheringWaves]);
        assert_eq!(temporary, Vec::<GameId>::new());
        assert_eq!(
            repeated,
            Vec::<GameId>::new(),
            "the streak continues through a temporary failure"
        );
    }

    #[test]
    fn a_success_ends_the_rejection_streak() {
        let mut resources = AllResources::default();
        let mut rejected = HashSet::new();
        let rejection = || {
            vec![(
                GameId::WutheringWaves,
                Err(failure(FailureKind::CredentialsRejected)),
            )]
        };

        record(&mut resources, &mut rejected, rejection());
        record(
            &mut resources,
            &mut rejected,
            vec![(GameId::WutheringWaves, Ok(serde_json::json!([])))],
        );
        let after_success = record(&mut resources, &mut rejected, rejection());

        assert_eq!(after_success, vec![GameId::WutheringWaves]);
    }

    #[test]
    fn all_resources_omits_an_empty_status_map() {
        let v = serde_json::to_value(AllResources::default()).expect("serialize");
        assert!(
            v.get("status").is_none(),
            "empty status map should be skipped"
        );
    }

    #[test]
    fn all_resources_default_is_empty() {
        let r = AllResources::default();
        assert!(r.games.is_empty());
        assert!(r.last_updated.is_none());
    }

    #[test]
    fn all_resources_serde_roundtrip_empty() {
        let r = AllResources::default();
        let json = serde_json::to_string(&r).expect("serialize");
        let r2: AllResources = serde_json::from_str(&json).expect("deserialize");
        assert!(r2.games.is_empty());
        assert!(r2.last_updated.is_none());
    }

    #[test]
    fn all_resources_serde_roundtrip_with_data() {
        let mut r = AllResources::default();
        r.games
            .insert(GameId::GenshinImpact, serde_json::json!([{"stamina": 160}]));
        r.last_updated = Some(Timestamp::now());

        let json = serde_json::to_string(&r).expect("serialize");
        let r2: AllResources = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(r2.games.len(), 1);
        assert!(r2.last_updated.is_some());
    }

    #[test]
    fn all_resources_camel_case_keys() {
        let r = AllResources {
            last_updated: Some(Timestamp::now()),
            ..AllResources::default()
        };
        let v = serde_json::to_value(&r).expect("serialize");
        assert!(v.get("lastUpdated").is_some(), "should be camelCase");
        assert!(v.get("last_updated").is_none(), "should NOT be snake_case");
    }

    #[test]
    fn all_resources_empty_games_skipped() {
        let r = AllResources::default();
        let v = serde_json::to_value(&r).expect("serialize");
        assert!(
            v.get("games").is_none(),
            "empty games map should be skipped"
        );
    }

    #[test]
    fn all_daily_reward_status_default_is_empty() {
        let s = AllDailyRewardStatus::default();
        assert!(s.games.is_empty());
        assert!(s.last_checked.is_none());
    }

    #[test]
    fn all_daily_reward_status_serde_roundtrip() {
        let mut s = AllDailyRewardStatus::default();
        s.games.insert(
            GameId::HonkaiStarRail,
            serde_json::json!({"is_signed": true}),
        );
        s.last_checked = Some(Timestamp::now());

        let json = serde_json::to_string(&s).expect("serialize");
        let s2: AllDailyRewardStatus = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(s2.games.len(), 1);
        assert!(s2.last_checked.is_some());
    }

    #[test]
    fn all_daily_reward_status_camel_case_keys() {
        let s = AllDailyRewardStatus {
            last_checked: Some(Timestamp::now()),
            ..AllDailyRewardStatus::default()
        };
        let v = serde_json::to_value(&s).expect("serialize");
        assert!(v.get("lastChecked").is_some(), "should be camelCase");
        assert!(v.get("last_checked").is_none(), "should NOT be snake_case");
    }

    struct StubDailyRewardClient {
        game_id: GameId,
        fails: bool,
    }

    impl storekeeper_core::DynDailyRewardClient for StubDailyRewardClient {
        fn game_id(&self) -> GameId {
            self.game_id
        }

        fn get_reward_status_json(
            &self,
        ) -> std::pin::Pin<
            Box<
                dyn Future<
                        Output = Result<
                            serde_json::Value,
                            Box<dyn std::error::Error + Send + Sync>,
                        >,
                    > + Send
                    + '_,
            >,
        > {
            let result = if self.fails {
                Err("stub fetch failure".into())
            } else {
                Ok(serde_json::json!({"info": {"is_signed": true}}))
            };
            Box::pin(std::future::ready(result))
        }

        fn claim_daily_reward_json(
            &self,
        ) -> std::pin::Pin<
            Box<
                dyn Future<
                        Output = Result<
                            serde_json::Value,
                            Box<dyn std::error::Error + Send + Sync>,
                        >,
                    > + Send
                    + '_,
            >,
        > {
            Box::pin(async { Ok(serde_json::json!({"success": true})) })
        }
    }

    async fn state_with_daily_reward_clients(clients: &[(GameId, bool)]) -> AppState {
        let mut registry = DailyRewardRegistry::new();
        for &(game_id, fails) in clients {
            registry.register(Box::new(StubDailyRewardClient { game_id, fails }));
        }

        let state = AppState::new();
        state.inner.write().await.daily_reward_registry = Arc::new(registry);
        state
    }

    #[tokio::test]
    async fn refill_fetches_a_game_whose_status_is_absent() {
        let state = state_with_daily_reward_clients(&[
            (GameId::GenshinImpact, false),
            (GameId::HonkaiStarRail, false),
        ])
        .await;
        state
            .set_daily_reward_status(AllDailyRewardStatus {
                games: HashMap::from([(
                    GameId::HonkaiStarRail,
                    serde_json::json!({"info": {"is_signed": true}}),
                )]),
                last_checked: Some(Timestamp::now()),
            })
            .await;

        assert!(state.refill_missing_daily_reward_status().await);

        let status = state.get_daily_reward_status().await;
        assert!(
            status.games.contains_key(&GameId::GenshinImpact),
            "the game missing from the cache should be fetched back in"
        );
        assert!(status.games.contains_key(&GameId::HonkaiStarRail));
    }

    #[tokio::test]
    async fn refill_reports_no_change_when_every_game_is_cached() {
        let state = state_with_daily_reward_clients(&[(GameId::GenshinImpact, false)]).await;
        state
            .set_daily_reward_status(AllDailyRewardStatus {
                games: HashMap::from([(
                    GameId::GenshinImpact,
                    serde_json::json!({"info": {"is_signed": false}}),
                )]),
                last_checked: Some(Timestamp::now()),
            })
            .await;

        assert!(!state.refill_missing_daily_reward_status().await);

        let status = state.get_daily_reward_status().await;
        assert_eq!(
            status.games.get(&GameId::GenshinImpact),
            Some(&serde_json::json!({"info": {"is_signed": false}})),
            "a cached status must not be overwritten by the refill"
        );
    }

    #[tokio::test]
    async fn refill_reports_no_change_when_the_fetch_fails_again() {
        let state = state_with_daily_reward_clients(&[(GameId::GenshinImpact, true)]).await;

        assert!(!state.refill_missing_daily_reward_status().await);
        assert!(state.get_daily_reward_status().await.games.is_empty());
    }

    #[tokio::test]
    async fn apply_config_publishes_only_a_changed_poll_interval() {
        let state = AppState::new();
        let mut poll_interval = state.subscribe_poll_interval();
        let mut config = AppConfig::default();

        state
            .apply_config(config.clone(), SecretsConfig::default(), false)
            .await;
        assert!(
            !poll_interval
                .has_changed()
                .expect("the state keeps its sender"),
            "saving the same interval must not wake the polling loop"
        );

        config.general.poll_interval_secs = 45;
        state
            .apply_config(config, SecretsConfig::default(), false)
            .await;
        assert!(
            poll_interval
                .has_changed()
                .expect("the state keeps its sender")
        );
        assert_eq!(*poll_interval.borrow_and_update(), 45);
    }
}
