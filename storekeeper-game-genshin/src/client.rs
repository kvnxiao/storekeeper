//! Genshin Impact game client implementation.

use crate::error::Error;
use crate::error::Result;
use crate::resource::GenshinResource;
use jiff::Timestamp;
use serde::Deserialize;
use serde::Deserializer;
use storekeeper_client_hoyolab::HoyolabClient;
use storekeeper_core::CooldownResource;
use storekeeper_core::ExpeditionResource;
use storekeeper_core::GameClient;
use storekeeper_core::GameId;
use storekeeper_core::Region;
use storekeeper_core::StaminaResource;
use storekeeper_core::seconds_after;

/// Resin regeneration rate: 1 resin per 8 minutes = 480 seconds.
const RESIN_REGEN_SECONDS: u32 = 480;

/// Realm currency is credited in one hourly lump rather than per coin, so the
/// API's `current_home_coin` only moves on the hour.
const REALM_REGEN_SECONDS: u32 = 3600;

/// Coins per hourly credit at the "Fit for a King" adeptal energy tier. A
/// teapot below that tier credits fewer coins, so the estimate reads low.
const REALM_STEP_COINS: u32 = 30;

/// API response structure for Genshin daily note.
///
/// The `*_time` fields are seconds until the event, sent as strings.
#[derive(Debug, Clone, Deserialize)]
struct DailyNoteResponse {
    current_resin: u32,
    max_resin: u32,
    #[serde(deserialize_with = "seconds_from_string")]
    resin_recovery_time: u64,
    current_home_coin: u32,
    max_home_coin: u32,
    #[serde(deserialize_with = "seconds_from_string")]
    home_coin_recovery_time: u64,
    current_expedition_num: u32,
    max_expedition_num: u32,
    expeditions: Vec<ExpeditionInfo>,
    transformer: Option<TransformerInfo>,
}

/// Status of an expedition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum ExpeditionStatus {
    /// Expedition is still in progress.
    Ongoing,
    /// Expedition has finished and can be collected.
    Finished,
}

#[derive(Debug, Clone, Deserialize)]
struct ExpeditionInfo {
    #[serde(deserialize_with = "seconds_from_string")]
    remained_time: u64,
    /// URL to the avatar's side icon.
    #[expect(
        dead_code,
        reason = "deserialized from the API response but not yet surfaced to the UI"
    )]
    avatar_side_icon: String,
    /// Current status of the expedition.
    #[expect(
        dead_code,
        reason = "deserialized from the API response but not yet surfaced to the UI"
    )]
    status: ExpeditionStatus,
}

#[derive(Debug, Clone, Deserialize)]
struct TransformerInfo {
    obtained: bool,
    recovery_time: TransformerRecoveryTime,
}

/// Time until the transformer is ready, split into units.
#[derive(Debug, Clone, Deserialize)]
struct TransformerRecoveryTime {
    #[serde(rename = "Day")]
    day: u32,
    #[serde(rename = "Hour")]
    hour: u32,
    #[serde(rename = "Minute")]
    minute: u32,
    #[serde(rename = "Second")]
    second: u32,
    reached: bool,
}

fn seconds_from_string<'de, D>(deserializer: D) -> std::result::Result<u64, D::Error>
where
    D: Deserializer<'de>,
{
    let text = String::deserialize(deserializer)?;
    text.parse()
        .map_err(|e| serde::de::Error::custom(format!("invalid seconds string {text:?}: {e}")))
}

/// Genshin Impact game client.
#[derive(Debug, Clone)]
pub struct GenshinClient {
    hoyolab: HoyolabClient,
    uid: String,
    region: Region,
}

impl GenshinClient {
    /// Creates a new Genshin Impact client using a shared `HoyolabClient`.
    #[must_use]
    pub fn new(hoyolab: HoyolabClient, uid: impl Into<String>, region: Region) -> Self {
        Self {
            hoyolab,
            uid: uid.into(),
            region,
        }
    }

    /// Fetches the daily note data from the API.
    async fn fetch_daily_note(&self) -> Result<DailyNoteResponse> {
        tracing::debug!(uid = %self.uid, region = ?self.region, "Fetching Genshin daily note");
        let url = format!(
            "https://sg-public-api.hoyolab.com/event/game_record/genshin/api/dailyNote?server={}&role_id={}",
            self.region.genshin_region()?,
            self.uid
        );

        self.hoyolab.get(&url).await
    }
}

fn build_resources(note: &DailyNoteResponse, now: Timestamp) -> Vec<GenshinResource> {
    let mut resources = Vec::with_capacity(4);

    resources.push(GenshinResource::Resin(StaminaResource::new(
        note.current_resin,
        note.max_resin,
        seconds_after(now, note.resin_recovery_time),
        RESIN_REGEN_SECONDS,
    )));

    resources.push(GenshinResource::RealmCurrency(StaminaResource::stepped(
        note.current_home_coin,
        note.max_home_coin,
        seconds_after(now, note.home_coin_recovery_time),
        REALM_REGEN_SECONDS,
        REALM_STEP_COINS,
    )));

    if let Some(ref transformer) = note.transformer
        && transformer.obtained
    {
        let time = &transformer.recovery_time;
        let remaining = if time.reached {
            0
        } else {
            u64::from(time.day) * 86_400
                + u64::from(time.hour) * 3_600
                + u64::from(time.minute) * 60
                + u64::from(time.second)
        };
        let cooldown = CooldownResource::new(remaining == 0, seconds_after(now, remaining));
        resources.push(GenshinResource::ParametricTransformer(cooldown));
    }

    let earliest_finish = note
        .expeditions
        .iter()
        .map(|expedition| expedition.remained_time)
        .min();
    if earliest_finish.is_none() && note.current_expedition_num > 0 {
        tracing::warn!("Genshin reported active expeditions but expedition list is empty");
    }
    resources.push(GenshinResource::Expeditions(ExpeditionResource::new(
        note.current_expedition_num,
        note.max_expedition_num,
        seconds_after(now, earliest_finish.unwrap_or(0)),
    )));

    resources
}

impl GameClient for GenshinClient {
    type Resource = GenshinResource;
    type Error = Error;

    fn game_id(&self) -> GameId {
        GameId::GenshinImpact
    }

    async fn fetch_resources(&self) -> Result<Vec<Self::Resource>> {
        tracing::info!(game = "Genshin Impact", "Fetching game resources");
        let note = self.fetch_daily_note().await?;
        let resources = build_resources(&note, Timestamp::now());

        tracing::info!(
            resin = note.current_resin,
            max_resin = note.max_resin,
            realm_currency = note.current_home_coin,
            expeditions = note.current_expedition_num,
            "Genshin resources fetched successfully"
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

    /// A daily note with every resource present; tests override fields.
    fn note_fixture() -> serde_json::Value {
        json!({
            "current_resin": 100,
            "max_resin": 200,
            "resin_recovery_time": "28800",
            "current_home_coin": 1200,
            "max_home_coin": 2400,
            "home_coin_recovery_time": "144000",
            "current_expedition_num": 2,
            "max_expedition_num": 5,
            "expeditions": [
                { "remained_time": "7200", "avatar_side_icon": "", "status": "Ongoing" },
                { "remained_time": "1800", "avatar_side_icon": "", "status": "Ongoing" },
            ],
            "transformer": {
                "obtained": true,
                "recovery_time": {
                    "Day": 1,
                    "Hour": 2,
                    "Minute": 30,
                    "Second": 15,
                    "reached": false,
                },
            },
        })
    }

    fn note(fixture: serde_json::Value) -> DailyNoteResponse {
        serde_json::from_value(fixture).expect("fixture should match the daily note response")
    }

    fn with(
        mut fixture: serde_json::Value,
        key: &str,
        value: serde_json::Value,
    ) -> serde_json::Value {
        fixture[key] = value;
        fixture
    }

    #[test]
    fn maps_every_resource_from_the_daily_note() {
        let resources = build_resources(&note(note_fixture()), at("2026-01-01T00:00:00Z"));

        assert_eq!(
            resources,
            vec![
                GenshinResource::Resin(StaminaResource::new(
                    100,
                    200,
                    at("2026-01-01T08:00:00Z"),
                    480,
                )),
                GenshinResource::RealmCurrency(StaminaResource::stepped(
                    1200,
                    2400,
                    at("2026-01-02T16:00:00Z"),
                    3600,
                    30,
                )),
                GenshinResource::ParametricTransformer(CooldownResource::new(
                    false,
                    at("2026-01-02T02:30:15Z"),
                )),
                GenshinResource::Expeditions(ExpeditionResource::new(
                    2,
                    5,
                    at("2026-01-01T00:30:00Z"),
                )),
            ]
        );
    }

    #[test]
    fn transformer_is_ready_now_once_reached_or_without_time_left() {
        let reached = json!({
            "obtained": true,
            "recovery_time": { "Day": 1, "Hour": 2, "Minute": 0, "Second": 0, "reached": true },
        });
        let no_time_left = json!({
            "obtained": true,
            "recovery_time": { "Day": 0, "Hour": 0, "Minute": 0, "Second": 0, "reached": false },
        });

        for transformer in [reached, no_time_left] {
            let fixture = with(note_fixture(), "transformer", transformer);

            let resources = build_resources(&note(fixture), at("2026-01-01T00:00:00Z"));

            assert!(
                resources.contains(&GenshinResource::ParametricTransformer(
                    CooldownResource::new(true, at("2026-01-01T00:00:00Z"),)
                )),
                "the transformer should be ready now, got {resources:?}"
            );
        }
    }

    #[test]
    fn omits_the_transformer_until_it_is_obtained() {
        let not_obtained = with(
            note_fixture(),
            "transformer",
            json!({
                "obtained": false,
                "recovery_time": { "Day": 0, "Hour": 0, "Minute": 0, "Second": 0, "reached": false },
            }),
        );
        let missing = with(note_fixture(), "transformer", serde_json::Value::Null);

        for fixture in [not_obtained, missing] {
            let resources = build_resources(&note(fixture), at("2026-01-01T00:00:00Z"));

            assert!(
                !resources
                    .iter()
                    .any(|resource| matches!(resource, GenshinResource::ParametricTransformer(_))),
                "the transformer should be omitted, got {resources:?}"
            );
        }
    }

    #[test]
    fn empty_expedition_list_finishes_now() {
        let fixture = with(note_fixture(), "expeditions", json!([]));

        let resources = build_resources(&note(fixture), at("2026-01-01T00:00:00Z"));

        assert!(
            resources.contains(&GenshinResource::Expeditions(ExpeditionResource::new(
                2,
                5,
                at("2026-01-01T00:00:00Z"),
            )))
        );
    }

    #[test]
    fn rejects_a_recovery_time_that_is_not_a_count_of_seconds() {
        for value in ["-60", "soon"] {
            let fixture = with(note_fixture(), "resin_recovery_time", json!(value));

            let result = serde_json::from_value::<DailyNoteResponse>(fixture);

            assert!(
                result.is_err(),
                "{value:?} should be rejected, got {result:?}"
            );
        }
    }
}
