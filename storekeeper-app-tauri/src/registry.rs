//! Game client registry for dynamic client management.

use crate::events::AppEvent;
use crate::events::GameResourcePayload;
use crate::fetch_status::FetchFailure;
use crate::provider_batch;
use jiff::Timestamp;
use std::collections::HashMap;
use std::collections::HashSet;
use storekeeper_core::DynGameClient;
use storekeeper_core::GameId;
use tauri::AppHandle;
use tauri::Emitter;

/// Registry that holds type-erased game clients.
///
/// This allows storing different game client types in a single collection,
/// enabling dynamic iteration and fetching without explicit per-game fields.
pub(crate) struct GameClientRegistry {
    clients: HashMap<GameId, Box<dyn DynGameClient>>,
}

impl GameClientRegistry {
    /// Creates a new empty registry.
    #[must_use]
    pub(crate) fn new() -> Self {
        Self {
            clients: HashMap::new(),
        }
    }

    /// Registers a game client in the registry.
    ///
    /// If a client for the same game already exists, it will be replaced.
    pub(crate) fn register(&mut self, client: Box<dyn DynGameClient>) {
        let id = client.game_id();
        tracing::debug!(game_id = ?id, "Registering game client");
        self.clients.insert(id, client);
    }

    /// Returns the number of registered clients.
    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.clients.len()
    }

    /// Returns true if any clients are registered.
    #[must_use]
    pub(crate) fn has_any(&self) -> bool {
        !self.clients.is_empty()
    }

    /// Returns the games that currently have a registered client.
    #[must_use]
    pub(crate) fn game_ids(&self) -> HashSet<GameId> {
        self.clients.keys().copied().collect()
    }

    /// Fetches resources from all registered clients with rate limit awareness.
    ///
    /// Games are grouped by API provider:
    /// - Games using the same provider are fetched sequentially to avoid rate
    ///   limits
    /// - Different providers are fetched in parallel for efficiency
    ///
    /// Emits a per-game event after each successful fetch.
    /// Returns each game's JSON-serialized resources or its classified,
    /// logged failure.
    pub(crate) async fn fetch_all(&self, app_handle: &AppHandle) -> FetchResults {
        self.fetch(None, app_handle).await
    }

    /// Fetches resources from a subset of registered clients.
    ///
    /// Same as `fetch_all` but only processes games in the given set.
    pub(crate) async fn fetch_for_games(
        &self,
        game_ids: &HashSet<GameId>,
        app_handle: &AppHandle,
    ) -> FetchResults {
        self.fetch(Some(game_ids), app_handle).await
    }

    async fn fetch(
        &self,
        game_filter: Option<&HashSet<GameId>>,
        app_handle: &AppHandle,
    ) -> FetchResults {
        provider_batch::batch_by_provider(&self.clients, game_filter, |game_id, client| {
            let app_handle = app_handle.clone();
            Box::pin(async move {
                let result = client
                    .fetch_resources_json()
                    .await
                    .inspect(|resources| emit_game_resources(&app_handle, game_id, resources));
                (game_id, result)
            })
        })
        .await
        .into_iter()
        .map(|(game_id, result)| {
            (
                game_id,
                result.map_err(|e| fetch_failure(game_id, e.as_ref())),
            )
        })
        .collect()
    }
}

/// Each game's fetched resources, or the reason its fetch failed.
pub(crate) type FetchResults = HashMap<GameId, Result<serde_json::Value, FetchFailure>>;

fn fetch_failure(
    game_id: GameId,
    error: &(dyn std::error::Error + Send + Sync + 'static),
) -> FetchFailure {
    let failure = FetchFailure::from_error(error, Timestamp::now());
    tracing::warn!(
        game_id = ?game_id,
        kind = ?failure.kind,
        error = %failure.message,
        "Resource fetch failed"
    );
    failure
}

fn emit_game_resources(app_handle: &AppHandle, game_id: GameId, resources: &serde_json::Value) {
    let payload = GameResourcePayload {
        game_id,
        data: resources,
    };
    if let Err(e) = app_handle.emit(AppEvent::GameResourceUpdated.as_str(), &payload) {
        tracing::warn!(error = %e, "Failed to emit GameResourceUpdated event");
    }
}

impl Default for GameClientRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    use std::pin::Pin;

    type BoxError = Box<dyn std::error::Error + Send + Sync>;
    type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

    struct MockGameClient {
        id: GameId,
    }

    impl DynGameClient for MockGameClient {
        fn game_id(&self) -> GameId {
            self.id
        }

        fn game_name(&self) -> &'static str {
            "Mock Game"
        }

        fn fetch_resources_json(&self) -> BoxFuture<'_, Result<serde_json::Value, BoxError>> {
            Box::pin(async { Ok(serde_json::json!({"mock": true})) })
        }

        fn is_authenticated_dyn(&self) -> BoxFuture<'_, Result<bool, BoxError>> {
            Box::pin(async { Ok(true) })
        }
    }

    #[test]
    fn new_registry_is_empty() {
        let r = GameClientRegistry::new();
        assert_eq!(r.len(), 0);
        assert!(!r.has_any());
    }

    #[test]
    fn default_registry_is_empty() {
        let r = GameClientRegistry::default();
        assert_eq!(r.len(), 0);
        assert!(!r.has_any());
    }

    #[test]
    fn register_single_client() {
        let mut r = GameClientRegistry::new();
        r.register(Box::new(MockGameClient {
            id: GameId::GenshinImpact,
        }));
        assert_eq!(r.len(), 1);
        assert!(r.has_any());
    }

    #[test]
    fn register_multiple_clients() {
        let mut r = GameClientRegistry::new();
        r.register(Box::new(MockGameClient {
            id: GameId::GenshinImpact,
        }));
        r.register(Box::new(MockGameClient {
            id: GameId::HonkaiStarRail,
        }));
        r.register(Box::new(MockGameClient {
            id: GameId::WutheringWaves,
        }));
        assert_eq!(r.len(), 3);
    }

    #[test]
    fn duplicate_game_id_replaces() {
        let mut r = GameClientRegistry::new();
        r.register(Box::new(MockGameClient {
            id: GameId::GenshinImpact,
        }));
        r.register(Box::new(MockGameClient {
            id: GameId::GenshinImpact,
        }));
        assert_eq!(r.len(), 1, "duplicate should replace, not add");
    }

    #[test]
    fn register_all_four_games() {
        let mut r = GameClientRegistry::new();
        for &id in GameId::all() {
            r.register(Box::new(MockGameClient { id }));
        }
        assert_eq!(r.len(), 4);
    }
}
