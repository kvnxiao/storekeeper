//! Honkai: Star Rail note endpoint and resource mapping.

use crate::resource::HsrResource;
use jiff::Timestamp;
use serde::Deserialize;
use storekeeper_client_hoyolab::HoyolabGame;
use storekeeper_client_hoyolab::HoyolabGameClient;
use storekeeper_core::GameId;
use storekeeper_core::Region;
use storekeeper_core::StaminaResource;
use storekeeper_core::seconds_after;

/// Trailblaze Power regeneration rate: 1 power per 6 minutes = 360 seconds.
const POWER_REGEN_SECONDS: u32 = 360;

/// API response structure for HSR note.
#[derive(Debug, Deserialize)]
pub struct NoteResponse {
    current_stamina: u32,
    max_stamina: u32,
    /// Seconds until the power is full.
    stamina_recover_time: u64,
}

/// Honkai: Star Rail as a [`HoyolabGame`].
#[derive(Debug, Clone, Copy)]
pub struct Hsr;

/// Honkai: Star Rail game client.
pub type HsrClient = HoyolabGameClient<Hsr>;

impl HoyolabGame for Hsr {
    const GAME_ID: GameId = GameId::HonkaiStarRail;
    type Note = NoteResponse;
    type Resource = HsrResource;

    fn note_url(region: Region, uid: &str) -> storekeeper_client_hoyolab::Result<String> {
        Ok(format!(
            "https://bbs-api-os.hoyolab.com/game_record/hkrpg/api/note?server={}&role_id={uid}",
            region.hsr_region()?
        ))
    }

    fn build_resources(note: &NoteResponse, now: Timestamp) -> Vec<HsrResource> {
        vec![HsrResource::TrailblazePower(StaminaResource::new(
            note.current_stamina,
            note.max_stamina,
            seconds_after(now, note.stamina_recover_time),
            POWER_REGEN_SECONDS,
        ))]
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

        let resources = Hsr::build_resources(&note, at("2026-01-01T00:00:00Z"));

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

        let resources = Hsr::build_resources(&note, at("2026-01-01T00:00:00Z"));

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

    #[test]
    fn note_url_names_the_server_and_player() {
        let url = Hsr::note_url(Region::America, "600000001").expect("America has an HSR server");

        assert_eq!(
            url,
            "https://bbs-api-os.hoyolab.com/game_record/hkrpg/api/note?server=prod_official_usa&role_id=600000001"
        );
    }
}
