//! Game client shared by HoYoLab games that read one note endpoint.

use crate::client::HoyolabClient;
use crate::error::Error;
use crate::error::Result;
use jiff::Timestamp;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::marker::PhantomData;
use storekeeper_core::GameClient;
use storekeeper_core::GameId;
use storekeeper_core::Region;

/// A HoYoLab game whose resources come from one note endpoint.
pub trait HoyolabGame {
    /// The game the note belongs to.
    const GAME_ID: GameId;

    /// The note response the endpoint returns.
    type Note: DeserializeOwned + Send;

    /// The resource enum the note maps to.
    type Resource: Serialize + Send;

    /// Return the note URL for a player.
    ///
    /// # Errors
    ///
    /// Returns an error if the game has no server for `region`.
    fn note_url(region: Region, uid: &str) -> Result<String>;

    /// Map a note into resources, measuring every "seconds until" value from
    /// `now`.
    fn build_resources(note: &Self::Note, now: Timestamp) -> Vec<Self::Resource>;
}

/// Game client for any [`HoyolabGame`].
#[derive(Debug, Clone)]
pub struct HoyolabGameClient<G> {
    hoyolab: HoyolabClient,
    uid: String,
    region: Region,
    game: PhantomData<fn() -> G>,
}

impl<G> HoyolabGameClient<G> {
    /// Create a client for one player of game `G`.
    #[must_use]
    pub fn new(hoyolab: HoyolabClient, uid: impl Into<String>, region: Region) -> Self {
        Self {
            hoyolab,
            uid: uid.into(),
            region,
            game: PhantomData,
        }
    }
}

impl<G: HoyolabGame> GameClient for HoyolabGameClient<G> {
    type Resource = G::Resource;
    type Error = Error;

    fn game_id(&self) -> GameId {
        G::GAME_ID
    }

    async fn fetch_resources(&self) -> Result<Vec<Self::Resource>> {
        let game = G::GAME_ID.display_name();
        tracing::info!(game, "Fetching game resources");
        let url = G::note_url(self.region, &self.uid)?;
        tracing::debug!(game, uid = %self.uid, region = ?self.region, "Fetching HoYoLab note");
        let note: G::Note = self.hoyolab.get(&url).await?;
        let resources = G::build_resources(&note, Timestamp::now());
        tracing::info!(
            game,
            resources = resources.len(),
            "Game resources fetched successfully"
        );
        Ok(resources)
    }

    async fn is_authenticated(&self) -> Result<bool> {
        self.hoyolab.check_auth().await
    }
}
