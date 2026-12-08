//! Zenless Zone Zero note endpoint and resource mapping.

use crate::resource::ZzzResource;
use jiff::Timestamp;
use serde::Deserialize;
use storekeeper_client_hoyolab::HoyolabGame;
use storekeeper_client_hoyolab::HoyolabGameClient;
use storekeeper_core::GameId;
use storekeeper_core::Region;
use storekeeper_core::Seconds;
use storekeeper_core::StaminaResource;
use storekeeper_core::seconds_after;

/// Battery regeneration rate: 1 battery per 6 minutes = 360 seconds.
const BATTERY_REGEN_SECONDS: u32 = 360;

/// API response structure for ZZZ note.
#[derive(Debug, Deserialize)]
pub struct NoteResponse {
    energy: EnergyInfo,
    /// Engagement, the daily activity points.
    #[expect(
        dead_code,
        reason = "HoYoLab response field kept for future supplementary UI"
    )]
    vitality: Option<Progress>,
    #[expect(
        dead_code,
        reason = "HoYoLab response field kept for future supplementary UI"
    )]
    weekly_task: Option<WeeklyTask>,
    #[expect(
        dead_code,
        reason = "HoYoLab response field kept for future supplementary UI"
    )]
    bounty_commission: Option<BountyCommission>,
    /// Hollow Zero investigation points.
    #[expect(
        dead_code,
        reason = "HoYoLab response field kept for future supplementary UI"
    )]
    survey_points: Option<SurveyPoints>,
}

#[derive(Debug, Deserialize)]
struct EnergyInfo {
    progress: Progress,
    /// Seconds until the battery is full.
    restore: Seconds,
}

#[expect(
    dead_code,
    reason = "HoYoLab response field kept for future supplementary UI"
)]
#[derive(Debug, Deserialize)]
struct WeeklyTask {
    cur_point: u32,
    max_point: u32,
    /// Seconds until the weekly points reset.
    refresh_time: Seconds,
}

#[expect(
    dead_code,
    reason = "HoYoLab response field kept for future supplementary UI"
)]
#[derive(Debug, Deserialize)]
struct BountyCommission {
    /// Bounty commissions completed this week.
    num: u32,
    total: u32,
    /// Seconds until the bounty commissions reset.
    refresh_time: Seconds,
    unlock: Option<bool>,
}

#[expect(
    dead_code,
    reason = "HoYoLab response field kept for future supplementary UI"
)]
#[derive(Debug, Deserialize)]
struct SurveyPoints {
    num: u32,
    total: u32,
    is_max_level: bool,
}

#[derive(Debug, Deserialize)]
struct Progress {
    current: u32,
    max: u32,
}

/// Zenless Zone Zero as a [`HoyolabGame`].
#[derive(Debug, Clone, Copy)]
pub struct Zzz;

/// Zenless Zone Zero game client.
pub type ZzzClient = HoyolabGameClient<Zzz>;

impl HoyolabGame for Zzz {
    const GAME_ID: GameId = GameId::ZenlessZoneZero;
    type Note = NoteResponse;
    type Resource = ZzzResource;

    fn note_url(region: Region, uid: &str) -> storekeeper_client_hoyolab::Result<String> {
        Ok(format!(
            "https://sg-public-api.hoyolab.com/event/game_record_zzz/api/zzz/note?server={}&role_id={uid}",
            region.zzz_region()?
        ))
    }

    fn build_resources(note: &NoteResponse, now: Timestamp) -> Vec<ZzzResource> {
        vec![ZzzResource::Battery(StaminaResource::new(
            note.energy.progress.current,
            note.energy.progress.max,
            seconds_after(now, note.energy.restore.get()),
            BATTERY_REGEN_SECONDS,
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
    fn maps_the_battery_from_the_note() {
        let note = note(json!({
            "energy": {
                "progress": { "current": 200, "max": 240 },
                "restore": 14_400,
            },
        }));

        let resources = Zzz::build_resources(&note, at("2026-01-01T00:00:00Z"));

        assert_eq!(
            resources,
            vec![ZzzResource::Battery(StaminaResource::new(
                200,
                240,
                at("2026-01-01T04:00:00Z"),
                360,
            ))]
        );
    }

    #[test]
    fn full_battery_is_full_now() {
        let note = note(json!({
            "energy": {
                "progress": { "current": 240, "max": 240 },
                "restore": 0,
            },
        }));

        let resources = Zzz::build_resources(&note, at("2026-01-01T00:00:00Z"));

        assert_eq!(
            resources,
            vec![ZzzResource::Battery(StaminaResource::new(
                240,
                240,
                at("2026-01-01T00:00:00Z"),
                360,
            ))]
        );
    }

    #[test]
    fn note_url_names_the_server_and_player() {
        let url = Zzz::note_url(Region::America, "1000000001").expect("America has a ZZZ server");

        assert_eq!(
            url,
            "https://sg-public-api.hoyolab.com/event/game_record_zzz/api/zzz/note?server=prod_gf_us&role_id=1000000001"
        );
    }

    #[test]
    fn maps_the_same_battery_from_a_note_with_every_declared_field() {
        let note = note(json!({
            "energy": {
                "progress": { "current": 200, "max": 240 },
                "restore": 14_400,
            },
            "vitality": { "current": 300, "max": 400 },
            "weekly_task": { "cur_point": 600, "max_point": 1_300, "refresh_time": 86_400 },
            "bounty_commission": { "num": 2, "total": 4, "refresh_time": 172_800, "unlock": true },
            "survey_points": { "num": 5_000, "total": 8_000, "is_max_level": false },
        }));

        let resources = Zzz::build_resources(&note, at("2026-01-01T00:00:00Z"));

        assert_eq!(
            resources,
            vec![ZzzResource::Battery(StaminaResource::new(
                200,
                240,
                at("2026-01-01T04:00:00Z"),
                360,
            ))]
        );
    }
}
