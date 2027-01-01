//! Pure domain validation and parsing error types.

/// Errors returned by pure domain constructors and validators.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DomainError {
    /// A document or entity identifier violated the strict Firestore path allowlist.
    #[error("invalid identifier for {kind}: {reason}")]
    InvalidId {
        /// Identifier category (e.g., `user_id`, `doc_id`).
        kind: &'static str,
        /// Human-readable reason explaining the rejection.
        reason: String,
    },

    /// A string failed to parse into a known domain enum variant.
    #[error("invalid {kind} value: '{value}'")]
    InvalidEnumValue {
        /// Enum category name.
        kind: &'static str,
        /// Rejected raw input.
        value: String,
    },

    /// A calendar date string was not valid ISO 8601 `YYYY-MM-DD`.
    #[error("invalid calendar date '{value}': expected YYYY-MM-DD")]
    InvalidDate {
        /// Rejected date input.
        value: String,
    },

    /// A local time string was not valid 24-hour `HH:MM`.
    #[error("invalid time '{value}': expected 24-hour HH:MM")]
    InvalidTime {
        /// Rejected time input.
        value: String,
    },

    /// A timezone string was not a valid IANA timezone identifier.
    #[error("invalid timezone '{value}': expected a valid IANA timezone")]
    InvalidTimezone {
        /// Rejected timezone input.
        value: String,
    },
}
