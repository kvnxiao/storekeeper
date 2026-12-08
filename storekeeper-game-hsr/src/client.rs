//! Honkai: Star Rail game client implementation.

use crate::error::Error;
use crate::error::Result;
use crate::resource::HsrResource;
use jiff::Timestamp;
use serde::Deserialize;
use storekeeper_client_hoyolab::HoyolabClient;
use storekeeper_core::GameClient;
use storekeeper_core::GameId;
use storekeeper_core::Region;
use storekeeper_core::StaminaResource;
use storekeeper_core::seconds_after;

/// Trailblaze Power regeneration rate: 1 power per 6 minutes = 360 seconds.
const POWER_REGEN_SECONDS: u32 = 360;

/// API response structure for HSR note.
#[derive(Debug, Deserialize)]
struct NoteResponse {
    current_stamina: u32,
    max_stamina: u32,
    /// Seconds until the power is full.
    stamina_recover_time: u64,
}

/// Honkai: Star Rail game client.
#[derive(Debug, Clone)]
pub struct HsrClient {
    hoyolab: HoyolabClient,
    uid: String,
    region: Region,
}

impl HsrClient {
    /// Creates a new HSR client using a shared `HoyolabClient`.
    #[must_use]
    pub fn new(hoyolab: HoyolabClient, uid: impl Into<String>, region: Region) -> Self {
        Self {
            hoyolab,
            uid: uid.into(),
            region,
        }
    }

    /// Fetches the note data from the API.
    async fn fetch_note(&self) -> Result<NoteResponse> {
        tracing::debug!(uid = %self.uid, region = ?self.region, "Fetching HSR note");
        let url = format!(
            "https://bbs-api-os.hoyolab.com/game_record/hkrpg/api/note?server={}&role_id={}",
            self.region.hsr_region()?,
            self.uid
        );

        self.hoyolab.get(&url).await
    }
}

fn build_resources(note: &NoteResponse, now: Timestamp) -> Vec<HsrResource> {
    vec![HsrResource::TrailblazePower(StaminaResource::new(
        note.current_stamina,
        note.max_stamina,
        seconds_after(now, note.stamina_recover_time),
        POWER_REGEN_SECONDS,
    ))]
}

impl GameClient for HsrClient {
    type Resource = HsrResource;
    type Error = Error;

    fn game_id(&self) -> GameId {
        GameId::HonkaiStarRail
    }

    async fn fetch_resources(&self) -> Result<Vec<Self::Resource>> {
        tracing::info!(game = "Honkai: Star Rail", "Fetching game resources");
        let note = self.fetch_note().await?;
        let resources = build_resources(&note, Timestamp::now());

        tracing::info!(
            trailblaze_power = note.current_stamina,
            max_power = note.max_stamina,
            "HSR resources fetched successfully"
        );

        Ok(resources)
    }

    async fn is_authenticated(&self) -> Result<bool> {
        self.hoyolab.check_auth().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn at(text: &str) -> Timestamp {
        text.parse().expect("fixture timestamp should parse")
    }

    fn note(fixture: serde_json::Value) -> NoteResponse {
        serde_json::from_value(fixture).expect("fixture should match the note response")
    }

    #[test]
    fn maps_trailblaze_power_from_the_note() {
        let note = note(json!({
            "current_stamina": 180,
            "max_stamina": 240,
            "stamina_recover_time": 21_600,
        }));

        let resources = build_resources(&note, at("2026-01-01T00:00:00Z"));

        assert_eq!(
            resources,
            vec![HsrResource::TrailblazePower(StaminaResource::new(
                180,
                240,
                at("2026-01-01T06:00:00Z"),
                360,
            ))]
        );
    }

    #[test]
    fn full_power_is_full_now() {
        let note = note(json!({
            "current_stamina": 240,
            "max_stamina": 240,
            "stamina_recover_time": 0,
        }));

        let resources = build_resources(&note, at("2026-01-01T00:00:00Z"));

        assert_eq!(
            resources,
            vec![HsrResource::TrailblazePower(StaminaResource::new(
                240,
                240,
                at("2026-01-01T00:00:00Z"),
                360,
            ))]
        );
    }
}
