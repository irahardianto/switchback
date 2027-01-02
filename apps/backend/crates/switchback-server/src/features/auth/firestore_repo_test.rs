use super::*;
use crate::firestore::StaticTokenProvider;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::IntoResponse as _;
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use chrono::TimeZone;
use serde_json::{Value, json};
use std::sync::Mutex;
use tokio::net::TcpListener;

fn sample_user(now: DateTime<Utc>) -> User {
    let mut providers = BTreeMap::new();
    providers.insert(
        ProviderId::GarminPersonalApi,
        SecretMetadata {
            provider: ProviderId::GarminPersonalApi,
            configured: true,
            masked_suffix: Some("9999".into()),
            label: Some("Primary Garmin".into()),
            region: Some(GarminRegion::China),
            model_override: None,
            status: ProviderStatus::Active,
            last_error_code: None,
            updated_at: Some(now),
        },
    );
    User {
        uid: UserId::new("u-auth-1").unwrap(),
        email: "runner@example.com".into(),
        allowlist_status: AllowlistStatus::Allowed,
        auth_mode: AuthMode::Firebase,
        profile: Profile {
            display_name: "Runner".into(),
            photo_url: Some("https://example.com/pic.png".into()),
            timezone: "America/New_York".into(),
            units: Units::Metric,
            date_of_birth: NaiveDate::from_ymd_opt(1990, 5, 14),
            height_cm: Some(178),
            sex: Some(BiologicalSex::Female),
            primary_sports: vec![SportCategory::Running, SportCategory::Strength],
        },
        settings: UserSettings {
            morning_sync_time: "05:30".into(),
            evening_sync_time: "21:00".into(),
            auto_sync_enabled: true,
            garmin_region: GarminRegion::China,
            llm_provider_preference: LlmProviderPreference::Openrouter,
            llm_model: Some("anthropic/claude-haiku-5".into()),
            theme_preference: ThemePreference::Dark,
            coach_persona: CoachPersona::DataDriven,
            recovery_sensitivity: RecoverySensitivity::Conservative,
            updated_at: now,
        },
        toggles: UserToggles {
            sports: SportToggles::default(),
            metrics: MetricToggles::default(),
            updated_at: now,
        },
        providers,
        last_cron_sync_at: Some(now),
        last_cron_slot: Some("morning".into()),
        created_at: now,
        updated_at: now,
    }
}

fn sample_secret(now: DateTime<Utc>) -> StoredSecret {
    StoredSecret {
        provider: ProviderId::GarminPersonalApi,
        envelope: EncryptedEnvelope {
            wrapped_dek_b64: "d3JhcA==".into(),
            dek_nonce_b64: "ZG5vbmNl".into(),
            ciphertext_b64: "Y2lwaGVy".into(),
            data_nonce_b64: "bm9uY2U=".into(),
            aad_version: 1,
            kek_id: "kek-v1".into(),
        },
        masked_suffix: "9999".into(),
        label: Some("Garmin CN".into()),
        region: Some(GarminRegion::China),
        key_expires_at: Some(now),
        last_verified_at: Some(now),
        created_at: now,
        updated_at: now,
    }
}

#[test]
fn test_auth_firestore_user_codec_roundtrip_and_defaults() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 9, 0, 0).unwrap();
    let user = sample_user(now);
    let encoded_user = encode_user(&user);
    let decoded_user = decode_user(
        &user.uid,
        &FirestoreDocument {
            name: "users/u-auth-1".into(),
            fields: encoded_user,
        },
    );
    assert_eq!(decoded_user.email, "runner@example.com");
    assert_eq!(decoded_user.profile.height_cm, Some(178));
    assert_eq!(decoded_user.profile.primary_sports.len(), 2);
    assert_eq!(decoded_user.settings.morning_sync_time, "05:30");
    assert_eq!(decoded_user.settings.garmin_region, GarminRegion::China);
    assert_eq!(
        decoded_user.providers[&ProviderId::GarminPersonalApi].region,
        Some(GarminRegion::China)
    );
    assert_eq!(decoded_user.last_cron_slot.as_deref(), Some("morning"));

    let empty_user = decode_user(
        &user.uid,
        &FirestoreDocument {
            name: "users/u-auth-1".into(),
            fields: BTreeMap::new(),
        },
    );
    assert_eq!(empty_user.profile.display_name, "Switchback Athlete");
    assert_eq!(empty_user.settings.morning_sync_time, "04:00");
    assert_eq!(empty_user.settings.garmin_region, GarminRegion::Global);
}

#[test]
fn test_auth_firestore_secret_codec_roundtrip_and_missing_fields() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 9, 0, 0).unwrap();
    let secret = sample_secret(now);
    let decoded_secret = decode_secret(
        ProviderId::GarminPersonalApi,
        &FirestoreDocument {
            name: "users/u-auth-1/secrets/garmin_personal_api".into(),
            fields: encode_secret(&secret),
        },
    )
    .unwrap();
    assert_eq!(decoded_secret.masked_suffix, "9999");
    assert_eq!(decoded_secret.region, Some(GarminRegion::China));
    assert_eq!(decoded_secret.envelope.kek_id, "kek-v1");

    let missing_err = decode_secret(
        ProviderId::Gemini,
        &FirestoreDocument {
            name: "bad".into(),
            fields: BTreeMap::new(),
        },
    );
    assert!(matches!(missing_err, Err(AuthError::Internal(_))));
}

#[tokio::test]
async fn test_firestore_auth_repo_user_and_secret_crud_operations() {
    let commits: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let commits_ref = Arc::clone(&commits);
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 9, 0, 0).unwrap();
    let user_json = crate::firestore::encode_fields(&encode_user(&sample_user(now))).unwrap();
    let secret_json = crate::firestore::encode_fields(&encode_secret(&sample_secret(now))).unwrap();
    let prefix = "/v1/projects/p/databases/(default)/documents";

    let app = Router::new()
        .route(
            &format!("{prefix}/users/{{uid}}"),
            get(move |Path(uid): Path<String>| {
                let payload = user_json.clone();
                async move {
                    if uid == "missing" {
                        return (StatusCode::NOT_FOUND, Json(json!({}))).into_response();
                    }
                    Json(json!({ "name": format!("users/{uid}"), "fields": payload["fields"] }))
                        .into_response()
                }
            })
            .merge(patch(|Json(body): Json<Value>| async move {
                Json(json!({ "name": "users/u-auth-1", "fields": body["fields"] }))
            })),
        )
        .route(
            &format!("{prefix}/users/{{uid}}/secrets/{{provider}}"),
            get(move |Path((uid, _)): Path<(String, String)>| {
                let payload = secret_json.clone();
                async move {
                    if uid == "missing" {
                        return (StatusCode::NOT_FOUND, Json(json!({}))).into_response();
                    }
                    Json(json!({ "name": "secret", "fields": payload["fields"] })).into_response()
                }
            }),
        )
        .route(
            &format!("{prefix}:commit"),
            post(move |Json(body): Json<Value>| {
                commits_ref.lock().unwrap().push(body);
                async { Json(json!({ "writeResults": [] })) }
            }),
        );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = Arc::new(
        FirestoreClient::new_with_base_url(
            "p",
            format!("http://{addr}{prefix}"),
            Arc::new(StaticTokenProvider("owner".into())),
        )
        .unwrap(),
    );
    let repo = FirestoreAuthRepo::new(client);
    let uid = UserId::new("u-auth-1").unwrap();
    let missing = UserId::new("missing").unwrap();

    assert!(repo.get_user(&uid).await.unwrap().is_some());
    assert!(repo.get_user(&missing).await.unwrap().is_none());
    repo.upsert_user(&uid, &sample_user(now)).await.unwrap();

    assert!(
        repo.get_secret(&uid, ProviderId::GarminPersonalApi)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        repo.get_secret(&missing, ProviderId::Gemini)
            .await
            .unwrap()
            .is_none()
    );
    let meta = sample_user(now).providers[&ProviderId::GarminPersonalApi].clone();
    repo.upsert_secret(
        &uid,
        ProviderId::GarminPersonalApi,
        &sample_secret(now),
        &meta,
    )
    .await
    .unwrap();
    repo.delete_secret(&uid, ProviderId::GarminPersonalApi)
        .await
        .unwrap();

    let recorded = commits.lock().unwrap();
    assert_eq!(recorded.len(), 2);
    assert!(recorded[0]["writes"][0]["update"].is_object());
    assert!(recorded[1]["writes"][0]["delete"].is_string());
    handle.abort();
}
