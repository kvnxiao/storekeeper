//! Conversion of API durations into instants.

use jiff::SignedDuration;
use jiff::Timestamp;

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
}
