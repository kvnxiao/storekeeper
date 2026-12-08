//! Conversion of API durations into instants.

use jiff::SignedDuration;
use jiff::Timestamp;
use serde::Deserialize;
use serde::Deserializer;
use serde::de;
use std::fmt;

/// A count of seconds that the API sends as a JSON number or as a string of
/// digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seconds(u64);

impl Seconds {
    /// Return the count of seconds.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

impl<'de> Deserialize<'de> for Seconds {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_any(SecondsVisitor)
    }
}

struct SecondsVisitor;

impl de::Visitor<'_> for SecondsVisitor {
    type Value = Seconds;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a non-negative count of seconds, as a number or a string of digits")
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Seconds, E> {
        Ok(Seconds(value))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Seconds, E> {
        let Ok(seconds) = u64::try_from(value) else {
            return Err(E::invalid_value(de::Unexpected::Signed(value), &self));
        };
        Ok(Seconds(seconds))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Seconds, E> {
        value
            .parse()
            .map(Seconds)
            .map_err(|error| E::custom(format_args!("invalid count of seconds {value:?}: {error}")))
    }
}

/// Return the instant `seconds` after `now`.
///
/// Saturates at [`Timestamp::MAX`], because `seconds` comes from an API
/// response and a value past the representable range must not panic.
#[must_use]
pub fn seconds_after(now: Timestamp, seconds: u64) -> Timestamp {
    i64::try_from(seconds)
        .ok()
        .and_then(|seconds| now.checked_add(SignedDuration::from_secs(seconds)).ok())
        .unwrap_or(Timestamp::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().expect("fixture timestamp should parse")
    }

    #[test]
    fn zero_seconds_is_now() {
        assert_eq!(
            seconds_after(at("2026-01-01T00:00:00Z"), 0),
            at("2026-01-01T00:00:00Z")
        );
    }

    #[test]
    fn adds_the_seconds_to_now() {
        assert_eq!(
            seconds_after(at("2026-01-01T00:00:00Z"), 5_400),
            at("2026-01-01T01:30:00Z")
        );
    }

    #[test]
    fn saturates_past_the_representable_range() {
        let now = at("2026-01-01T00:00:00Z");

        assert_eq!(seconds_after(now, u64::MAX), Timestamp::MAX);
        assert_eq!(seconds_after(now, i64::MAX.unsigned_abs()), Timestamp::MAX);
    }

    #[test]
    fn seconds_read_from_a_number_or_a_string_of_digits() {
        let from_number: Seconds = serde_json::from_str("3600").expect("a number should parse");
        let from_string: Seconds =
            serde_json::from_str("\"3600\"").expect("a string of digits should parse");

        assert_eq!(from_number.get(), 3_600);
        assert_eq!(from_string.get(), 3_600);
    }

    #[test]
    fn seconds_reject_negative_or_non_numeric_values() {
        for json in ["-60", "\"-60\"", "\"soon\"", "1.5", "null"] {
            let result = serde_json::from_str::<Seconds>(json);

            assert!(result.is_err(), "{json} should be rejected, got {result:?}");
        }
    }
}
