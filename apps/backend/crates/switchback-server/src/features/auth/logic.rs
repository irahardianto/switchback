//! Pure validation, masking, and slot-ordering logic for the `auth` slice (ZERO I/O).

use std::collections::BTreeMap;
use std::str::FromStr as _;

use chrono_tz::Tz;
use switchback_domain::{
    ProviderId, SecretMetadata, validate_time_hhmm, validate_timezone as domain_validate_tz,
};
use zeroize::Zeroizing;

use crate::features::auth::error::AuthError;
use crate::features::auth::models::ApiKeyStatusResponse;

/// Minimum trimmed BYOK secret length required by `api_contracts.md` §4.
pub const MIN_API_KEY_LEN: usize = 12;
/// Maximum trimmed BYOK secret length allowed by `api_contracts.md` §4.
pub const MAX_API_KEY_LEN: usize = 4096;

/// Parses and validates a path `{provider}` parameter.
///
/// # Errors
/// Returns [`AuthError::Validation`] on field `provider` for unknown identifiers.
pub fn parse_provider_id(raw: &str) -> Result<ProviderId, AuthError> {
    ProviderId::from_str(raw).map_err(|_| AuthError::Validation {
        field: "provider".to_owned(),
        code: "invalid_provider".to_owned(),
        message: "provider must be one of: garmin_personal_api, typesafe_jev, gemini, openrouter"
            .to_owned(),
    })
}

/// Validates and trims a profile display name (`1..=80` chars, no control chars).
///
/// # Errors
/// Returns [`AuthError::Validation`] if empty, too long, or containing control characters.
pub fn validate_display_name(raw: &str) -> Result<String, AuthError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 80 {
        return Err(AuthError::Validation {
            field: "display_name".to_owned(),
            code: "length".to_owned(),
            message: "display_name must be between 1 and 80 characters".to_owned(),
        });
    }
    if has_control_char(trimmed) {
        return Err(AuthError::Validation {
            field: "display_name".to_owned(),
            code: "control_char".to_owned(),
            message: "display_name must not contain control characters".to_owned(),
        });
    }
    Ok(trimmed.to_owned())
}

/// Validates an IANA timezone identifier via `chrono-tz`.
///
/// # Errors
/// Returns [`AuthError::Validation`] on field `timezone`.
pub fn validate_timezone(raw: &str) -> Result<Tz, AuthError> {
    domain_validate_tz(raw.trim()).map_err(|_| AuthError::Validation {
        field: "timezone".to_owned(),
        code: "invalid_timezone".to_owned(),
        message: "timezone must be a valid IANA timezone identifier".to_owned(),
    })
}

/// Validates profile height in centimeters (`100..=250`).
///
/// # Errors
/// Returns [`AuthError::Validation`] on field `height_cm`.
pub fn validate_height_cm(value: i32) -> Result<i32, AuthError> {
    if !(100..=250).contains(&value) {
        return Err(AuthError::Validation {
            field: "height_cm".to_owned(),
            code: "range".to_owned(),
            message: "height_cm must be between 100 and 250".to_owned(),
        });
    }
    Ok(value)
}

/// Validates a 24-hour `HH:MM` sync schedule time string.
///
/// # Errors
/// Returns [`AuthError::Validation`] on the supplied `field`.
pub fn validate_sync_time(field: &str, raw: &str) -> Result<String, AuthError> {
    let trimmed = raw.trim();
    validate_time_hhmm(trimmed).map_err(|_| AuthError::Validation {
        field: field.to_owned(),
        code: "invalid_time".to_owned(),
        message: format!("{field} must match 24-hour HH:MM format"),
    })?;
    Ok(trimmed.to_owned())
}

/// Validates an optional LLM model override string (`1..=80` chars, no control chars).
///
/// # Errors
/// Returns [`AuthError::Validation`] on field `llm_model`.
pub fn validate_llm_model(raw: &str) -> Result<String, AuthError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 80 || has_control_char(trimmed) {
        return Err(AuthError::Validation {
            field: "llm_model".to_owned(),
            code: "invalid_model".to_owned(),
            message: "llm_model must be 1..=80 printable characters".to_owned(),
        });
    }
    Ok(trimmed.to_owned())
}

/// Validates and trims a plaintext BYOK API key into a zeroized buffer.
///
/// # Errors
/// Returns [`AuthError::Validation`] on field `api_key` without echoing the secret.
pub fn validate_api_key(raw: &str) -> Result<Zeroizing<String>, AuthError> {
    let trimmed = raw.trim();
    let len = trimmed.len();
    if !(MIN_API_KEY_LEN..=MAX_API_KEY_LEN).contains(&len) {
        return Err(AuthError::Validation {
            field: "api_key".to_owned(),
            code: "length".to_owned(),
            message: format!(
                "api_key must be between {MIN_API_KEY_LEN} and {MAX_API_KEY_LEN} characters"
            ),
        });
    }
    if has_control_char(trimmed) {
        return Err(AuthError::Validation {
            field: "api_key".to_owned(),
            code: "control_char".to_owned(),
            message: "api_key must not contain ASCII control characters".to_owned(),
        });
    }
    Ok(Zeroizing::new(trimmed.to_owned()))
}

/// Returns the last 4 characters of a trimmed BYOK key per `api_contracts.md` §4.
#[must_use]
pub fn mask_api_key(trimmed: &str) -> Option<String> {
    let char_count = trimmed.chars().count();
    if char_count < MIN_API_KEY_LEN {
        return None;
    }
    Some(trimmed.chars().skip(char_count - 4).collect())
}

/// Validates an optional API key display label (`1..=60` chars, no control chars).
///
/// # Errors
/// Returns [`AuthError::Validation`] on field `label`.
pub fn validate_label(raw: &str) -> Result<String, AuthError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 60 || has_control_char(trimmed) {
        return Err(AuthError::Validation {
            field: "label".to_owned(),
            code: "invalid_label".to_owned(),
            message: "label must be 1..=60 printable characters".to_owned(),
        });
    }
    Ok(trimmed.to_owned())
}

/// Always produces all 4 BYOK slots in exact deterministic order from user metadata.
#[must_use]
pub fn build_api_key_slots(
    providers: &BTreeMap<ProviderId, SecretMetadata>,
) -> Vec<ApiKeyStatusResponse> {
    ProviderId::ALL
        .into_iter()
        .map(|provider| {
            providers.get(&provider).map_or_else(
                || ApiKeyStatusResponse::unconfigured(provider),
                ApiKeyStatusResponse::from,
            )
        })
        .collect()
}

fn has_control_char(value: &str) -> bool {
    value.bytes().any(|b| b.is_ascii_control())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_provider_id_accepts_known_and_rejects_unknown() {
        assert_eq!(
            parse_provider_id("garmin_personal_api").unwrap(),
            ProviderId::GarminPersonalApi
        );
        assert_eq!(
            parse_provider_id("openrouter").unwrap(),
            ProviderId::Openrouter
        );
        assert!(matches!(
            parse_provider_id("anthropic"),
            Err(AuthError::Validation { field, .. }) if field == "provider"
        ));
    }

    #[test]
    fn test_validate_and_mask_api_key() {
        let key = validate_api_key("  sk-test-secret-9f2A  ").unwrap();
        assert_eq!(key.as_str(), "sk-test-secret-9f2A");
        assert_eq!(mask_api_key(&key).as_deref(), Some("9f2A"));
        assert!(validate_api_key("too-short").is_err());
        assert!(validate_api_key("valid-length\nwith-newline").is_err());
        assert_eq!(mask_api_key("short"), None);
    }

    #[test]
    fn test_validate_profile_and_settings_fields() {
        assert_eq!(
            validate_display_name("  Alex Mercer ").unwrap(),
            "Alex Mercer"
        );
        assert!(validate_display_name("   ").is_err());
        assert!(validate_height_cm(178).is_ok());
        assert!(validate_height_cm(99).is_err());
        assert!(validate_height_cm(251).is_err());
        assert!(validate_timezone("America/Denver").is_ok());
        assert!(validate_timezone("Invalid/Zone").is_err());
        assert!(validate_sync_time("morning_sync_time", "04:00").is_ok());
        assert!(validate_sync_time("morning_sync_time", "25:00").is_err());
        assert!(validate_label("Primary key").is_ok());
        assert!(validate_label("").is_err());
        assert!(validate_llm_model("gemini-3.5-flash-lite").is_ok());
        assert!(validate_llm_model("bad\tmodel").is_err());
    }

    #[test]
    fn test_build_api_key_slots_always_returns_four_in_order() {
        let slots = build_api_key_slots(&BTreeMap::new());
        let names: Vec<&str> = slots.iter().map(|s| s.provider.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "garmin_personal_api",
                "typesafe_jev",
                "gemini",
                "openrouter"
            ]
        );
        assert!(
            slots
                .iter()
                .all(|s| !s.configured && s.masked_suffix.is_none())
        );
    }
}
