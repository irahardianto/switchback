//! Strict identifier newtypes and scalar format validators.
//!
//! All IDs interpolated into Firestore REST paths must match `^[A-Za-z0-9_-]{1,128}$`
//! and reject `.`, `..`, `/`, and reserved `__.*__` document names.

use std::fmt;
use std::str::FromStr;

use chrono::NaiveDate;
use chrono_tz::Tz;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uuid::Uuid;

use crate::error::DomainError;

/// Maximum permitted length of a Firestore document ID segment.
pub const MAX_DOC_ID_LEN: usize = 128;

/// Validates a Firestore document ID segment against `^[A-Za-z0-9_-]{1,128}$`
/// while rejecting `.`, `..`, `/`, and reserved `__.*__` names.
///
/// # Errors
/// Returns [`DomainError::InvalidId`] if the value violates any constraint.
pub fn validate_doc_id(raw: &str) -> Result<(), DomainError> {
    if raw.is_empty() {
        return Err(DomainError::InvalidId {
            kind: "doc_id",
            reason: "cannot be empty".to_owned(),
        });
    }
    if raw.len() > MAX_DOC_ID_LEN {
        return Err(DomainError::InvalidId {
            kind: "doc_id",
            reason: format!("exceeds maximum length of {MAX_DOC_ID_LEN} bytes"),
        });
    }
    if raw == "." || raw == ".." {
        return Err(DomainError::InvalidId {
            kind: "doc_id",
            reason: "cannot be '.' or '..'".to_owned(),
        });
    }
    if raw.len() >= 4 && raw.starts_with("__") && raw.ends_with("__") {
        return Err(DomainError::InvalidId {
            kind: "doc_id",
            reason: "reserved '__.*__' identifier is disallowed".to_owned(),
        });
    }
    if !raw
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(DomainError::InvalidId {
            kind: "doc_id",
            reason: "must contain only ASCII letters, digits, '_', or '-'".to_owned(),
        });
    }
    Ok(())
}

/// Validates a strict ISO 8601 calendar date (`YYYY-MM-DD`).
///
/// # Errors
/// Returns [`DomainError::InvalidDate`] if `raw` does not strictly match `YYYY-MM-DD`.
pub fn validate_date_str(raw: &str) -> Result<NaiveDate, DomainError> {
    let bytes = raw.as_bytes();
    let valid_shape = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(idx, b)| idx == 4 || idx == 7 || b.is_ascii_digit());
    if !valid_shape {
        return Err(DomainError::InvalidDate {
            value: raw.to_owned(),
        });
    }
    NaiveDate::parse_from_str(raw, "%Y-%m-%d").map_err(|_| DomainError::InvalidDate {
        value: raw.to_owned(),
    })
}

/// Validates a 24-hour local time-of-day string (`^([01][0-9]|2[0-3]):[0-5][0-9]$`).
///
/// # Errors
/// Returns [`DomainError::InvalidTime`] if `raw` is not valid `HH:MM`.
pub fn validate_time_hhmm(raw: &str) -> Result<(), DomainError> {
    let bytes = raw.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' {
        return Err(DomainError::InvalidTime {
            value: raw.to_owned(),
        });
    }
    if !bytes[0].is_ascii_digit()
        || !bytes[1].is_ascii_digit()
        || !bytes[3].is_ascii_digit()
        || !bytes[4].is_ascii_digit()
    {
        return Err(DomainError::InvalidTime {
            value: raw.to_owned(),
        });
    }
    let hour = (bytes[0] - b'0') * 10 + (bytes[1] - b'0');
    let minute = (bytes[3] - b'0') * 10 + (bytes[4] - b'0');
    if hour > 23 || minute > 59 {
        return Err(DomainError::InvalidTime {
            value: raw.to_owned(),
        });
    }
    Ok(())
}

/// Validates an IANA timezone string via `chrono-tz`.
///
/// # Errors
/// Returns [`DomainError::InvalidTimezone`] if `raw` is not recognized.
pub fn validate_timezone(raw: &str) -> Result<Tz, DomainError> {
    raw.parse::<Tz>().map_err(|_| DomainError::InvalidTimezone {
        value: raw.to_owned(),
    })
}

macro_rules! define_id {
    ($name:ident, $doc:literal, $kind:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            /// Constructs a validated identifier from a string slice.
            ///
            /// # Errors
            /// Returns [`DomainError::InvalidId`] if the identifier violates Firestore ID rules.
            pub fn new(raw: impl Into<String>) -> Result<Self, DomainError> {
                let value = raw.into();
                validate_doc_id(&value).map_err(|err| match err {
                    DomainError::InvalidId { reason, .. } => DomainError::InvalidId {
                        kind: $kind,
                        reason,
                    },
                    other => other,
                })?;
                Ok(Self(value))
            }

            /// Generates a new random UUID v4 identifier.
            #[must_use]
            pub fn generate() -> Self {
                Self(Uuid::new_v4().to_string())
            }

            /// Borrows the underlying identifier string slice.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }

            /// Consumes the wrapper and returns the inner owned string.
            #[must_use]
            pub fn into_inner(self) -> String {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl FromStr for $name {
            type Err = DomainError;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::new(s)
            }
        }

        impl TryFrom<String> for $name {
            type Error = DomainError;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }

        impl TryFrom<&str> for $name {
            type Error = DomainError;

            fn try_from(value: &str) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl Serialize for $name {
            fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
            where
                S: Serializer,
            {
                serializer.serialize_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: Deserializer<'de>,
            {
                let raw = String::deserialize(deserializer)?;
                Self::new(raw).map_err(serde::de::Error::custom)
            }
        }
    };
}

define_id!(
    UserId,
    "Validated tenant/user identifier (Firebase Auth UID).",
    "user_id"
);
define_id!(
    ActivityId,
    "Validated activity document identifier.",
    "activity_id"
);
define_id!(PlanId, "Validated training plan identifier.", "plan_id");
define_id!(
    WorkoutId,
    "Validated planned workout/session identifier.",
    "workout_id"
);
define_id!(
    ProposalId,
    "Validated adaptive proposal identifier.",
    "proposal_id"
);
define_id!(
    LifeEventId,
    "Validated life event identifier.",
    "life_event_id"
);
define_id!(SyncJobId, "Validated sync job identifier.", "sync_job_id");
define_id!(
    ConversationId,
    "Validated coach conversation identifier.",
    "conversation_id"
);
define_id!(
    MessageId,
    "Validated coach message identifier.",
    "message_id"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_doc_id_accepts_valid_identifiers() {
        assert!(validate_doc_id("dev-athlete-001").is_ok());
        assert!(validate_doc_id("garmin_personal_api__18492017482").is_ok());
        assert!(validate_doc_id(&"a".repeat(128)).is_ok());
        assert!(validate_doc_id("__").is_ok());
        assert!(validate_doc_id("___").is_ok());
    }

    #[test]
    fn test_validate_doc_id_rejects_traversal_and_reserved_names() {
        assert!(validate_doc_id("").is_err());
        assert!(validate_doc_id(".").is_err());
        assert!(validate_doc_id("..").is_err());
        assert!(validate_doc_id("a/b").is_err());
        assert!(validate_doc_id("a\\b").is_err());
        assert!(validate_doc_id("a.b").is_err());
        assert!(validate_doc_id("has space").is_err());
        assert!(validate_doc_id("__name__").is_err());
        assert!(validate_doc_id("__reserved__").is_err());
        assert!(validate_doc_id(&"a".repeat(129)).is_err());
    }

    #[test]
    fn test_validate_date_str_strict_iso_format() {
        assert!(validate_date_str("2026-12-31").is_ok());
        assert!(validate_date_str("2026-13-01").is_err());
        assert!(validate_date_str("2026-2-3").is_err());
        assert!(validate_date_str("2026/12/31").is_err());
    }

    #[test]
    fn test_validate_time_hhmm_valid_and_invalid() {
        assert!(validate_time_hhmm("00:00").is_ok());
        assert!(validate_time_hhmm("04:00").is_ok());
        assert!(validate_time_hhmm("23:59").is_ok());
        assert!(validate_time_hhmm("24:00").is_err());
        assert!(validate_time_hhmm("12:60").is_err());
        assert!(validate_time_hhmm("4:00").is_err());
        assert!(validate_time_hhmm("04:0a").is_err());
    }

    #[test]
    fn test_validate_timezone_accepts_iana_and_rejects_unknown() {
        assert_eq!(
            validate_timezone("America/Denver").unwrap(),
            Tz::America__Denver
        );
        assert_eq!(validate_timezone("UTC").unwrap(), Tz::UTC);
        assert!(validate_timezone("Mars/Olympus").is_err());
    }

    #[test]
    fn test_user_id_serde_validates_on_deserialize() {
        let valid: UserId = serde_json::from_str("\"dev-athlete-001\"").unwrap();
        assert_eq!(valid.as_str(), "dev-athlete-001");
        assert!(serde_json::from_str::<UserId>("\"../admin\"").is_err());
    }
}
