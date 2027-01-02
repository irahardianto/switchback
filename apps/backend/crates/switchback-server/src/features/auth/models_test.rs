use super::*;
use chrono::TimeZone;
use serde_json::json;
use switchback_domain::ProposalId;

#[test]
fn test_auth_models_user_and_toggle_conversions() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 10, 0, 0).unwrap();
    let user = User::new_with_defaults(
        switchback_domain::UserId::new("u1").unwrap(),
        "dev@example.com",
        "Dev".into(),
        AuthMode::DevBypass,
        now,
    );
    let me = AuthMeResponse::from(&user);
    assert_eq!(me.uid, "u1");
    assert_eq!(me.auth_mode, "dev_bypass");

    let settings = UserSettingsResponse::from(&user.settings);
    assert_eq!(
        settings.sync.morning_sync_time,
        user.settings.morning_sync_time
    );

    let toggles = UserTogglesResponse::from(&user.toggles);
    assert_eq!(toggles.sports.len(), SportCategory::ALL.len());
    assert_eq!(toggles.metrics.len(), MetricToggleKey::ALL.len());

    let req: UpdateTogglesRequest = serde_json::from_value(json!({
        "sports": { "running": true, "cycling": false },
        "metrics": { "hrv": true }
    }))
    .unwrap();
    let (sp, mt) = req.into_domain();
    assert!(sp.is_enabled(SportCategory::Running));
    assert!(!sp.is_enabled(SportCategory::Cycling));
    assert!(mt.is_enabled(MetricToggleKey::Hrv));
}

#[test]
fn test_auth_models_api_keys_redaction_and_double_option_patch() {
    let unconf = ApiKeyStatusResponse::unconfigured(ProviderId::Gemini);
    assert!(!unconf.configured);
    assert_eq!(unconf.provider, "gemini");
    let from_meta =
        ApiKeyStatusResponse::from(&SecretMetadata::unconfigured(ProviderId::Openrouter));
    assert_eq!(from_meta.provider, "openrouter");

    let upsert = UpsertApiKeyRequest {
        api_key: "sk-super-secret-value".into(),
        label: Some("Main".into()),
        region: Some(GarminRegion::Global),
    };
    let debug = format!("{upsert:?}");
    assert!(debug.contains("[REDACTED]"));
    assert!(!debug.contains("sk-super-secret-value"));

    assert_eq!(auth_mode_wire(AuthMode::Firebase), "firebase");
    assert_eq!(auth_mode_wire(AuthMode::DevBypass), "dev_bypass");

    let patch_null: UpdateProfileRequest = serde_json::from_value(json!({
        "date_of_birth": null,
        "height_cm": null,
        "sex": null
    }))
    .unwrap();
    assert_eq!(patch_null.date_of_birth, Some(None));
    assert_eq!(patch_null.height_cm, Some(None));
    assert_eq!(patch_null.sex, Some(None));
    let _ = ProposalId::new("unused-check");
}
