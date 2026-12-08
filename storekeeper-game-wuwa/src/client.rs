//! Wuthering Waves game client implementation.

use crate::error::Error;
use crate::error::Result;
use crate::resource::WuwaResource;
use jiff::Timestamp;
use serde::Deserialize;
use serde::Deserializer;
use storekeeper_client_kuro::KuroClient;
use storekeeper_core::GameClient;
use storekeeper_core::GameId;
use storekeeper_core::Region;
use storekeeper_core::StaminaResource;

/// Waveplate regeneration rate: 1 waveplate per 6 minutes = 360 seconds.
const WAVEPLATE_REGEN_SECONDS: u32 = 360;

/// API response structure for WuWa role data.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RoleDataResponse {
    base: BaseInfo,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct BaseInfo {
    energy: u32,
    max_energy: u32,
    /// Instant the waveplates are full, or `None` when the API sends 0.
    #[serde(deserialize_with = "millisecond_timestamp_or_zero")]
    energy_recover_time: Option<Timestamp>,
}

fn millisecond_timestamp_or_zero<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<Timestamp>, D::Error>
where
    D: Deserializer<'de>,
{
    let millis = u64::deserialize(deserializer)?;
    if millis == 0 {
        return Ok(None);
    }
    i64::try_from(millis)
        .ok()
        .and_then(|millis| Timestamp::from_millisecond(millis).ok())
        .map(Some)
        .ok_or_else(|| serde::de::Error::custom(format!("invalid millisecond timestamp: {millis}")))
}

/// Wuthering Waves game client.
#[derive(Debug, Clone)]
pub struct WuwaClient {
    kuro: KuroClient,
    uid: String,
    region: Region,
}

impl WuwaClient {
    /// Creates a new WuWa client.
    ///
    /// # Errors
    ///
    /// Returns an error if the Kuro client cannot be created.
    pub fn new(
        oauth_code: impl Into<String>,
        uid: impl Into<String>,
        region: Region,
    ) -> Result<Self> {
        let kuro = KuroClient::new(oauth_code)?;
        Ok(Self {
            kuro,
            uid: uid.into(),
            region,
        })
    }

    /// Fetches the role data from the API.
    async fn fetch_role_data(&self) -> Result<RoleDataResponse> {
        tracing::debug!(
            uid = %self.uid,
            region = ?self.region,
            "Fetching WuWa role data"
        );
        self.kuro
            .query_role(&self.uid, self.region.wuwa_region()?)
            .await
    }
}

fn build_resources(data: &RoleDataResponse, now: Timestamp) -> Vec<WuwaResource> {
    vec![WuwaResource::Waveplates(StaminaResource::new(
        data.base.energy,
        data.base.max_energy,
        data.base.energy_recover_time.unwrap_or(now),
        WAVEPLATE_REGEN_SECONDS,
    ))]
}

impl GameClient for WuwaClient {
    type Resource = WuwaResource;
    type Error = Error;

    fn game_id(&self) -> GameId {
        GameId::WutheringWaves
    }

    async fn fetch_resources(&self) -> Result<Vec<Self::Resource>> {
        tracing::info!(game = "Wuthering Waves", "Fetching game resources");
        let data = self.fetch_role_data().await?;
        let resources = build_resources(&data, Timestamp::now());

        tracing::info!(
            waveplates = data.base.energy,
            max_waveplates = data.base.max_energy,
            "WuWa resources fetched successfully"
        );

        Ok(resources)
    }

    async fn is_authenticated(&self) -> Result<bool> {
        self.kuro
            .check_auth(&self.uid, self.region.wuwa_region()?)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn at(text: &str) -> Timestamp {
        text.parse().expect("fixture timestamp should parse")
    }

    fn role_data(fixture: serde_json::Value) -> RoleDataResponse {
        serde_json::from_value(fixture).expect("fixture should match the role data response")
    }

    #[test]
    fn maps_waveplates_from_the_role_data() {
        let data = role_data(json!({
            "Base": {
                "Energy": 180,
                "MaxEnergy": 240,
                "EnergyRecoverTime": 1_767_232_800_000_u64,
            },
        }));

        let resources = build_resources(&data, at("2026-01-01T00:00:00Z"));

        assert_eq!(
            resources,
            vec![WuwaResource::Waveplates(StaminaResource::new(
                180,
                240,
                at("2026-01-01T02:00:00Z"),
                360,
            ))]
        );
    }

    #[test]
    fn zero_recover_time_is_full_now() {
        let data = role_data(json!({
            "Base": { "Energy": 240, "MaxEnergy": 240, "EnergyRecoverTime": 0 },
        }));

        let resources = build_resources(&data, at("2026-01-01T00:00:00Z"));

        assert_eq!(
            resources,
            vec![WuwaResource::Waveplates(StaminaResource::new(
                240,
                240,
                at("2026-01-01T00:00:00Z"),
                360,
            ))]
        );
    }

    #[test]
    fn rejects_a_recover_time_outside_the_timestamp_range() {
        let result = serde_json::from_value::<RoleDataResponse>(json!({
            "Base": { "Energy": 240, "MaxEnergy": 240, "EnergyRecoverTime": u64::MAX },
        }));

        assert!(result.is_err(), "expected an error, got {result:?}");
    }
}
