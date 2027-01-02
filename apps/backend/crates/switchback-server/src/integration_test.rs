use super::*;
use crate::config::AppEnv;
use crate::features::coach::CoachToolsPort;
use crate::features::coach::models::ProposalDiffInput;
use crate::features::readiness::models::OverviewQuery;
use crate::integration_coach::{
    MAX_COMPACT_COMPARISONS_CHARS, build_coach_proposal_diff, format_compact_comparisons,
    map_proposals_err,
};
use chrono::TimeZone;
use std::collections::BTreeMap;
use switchback_ai::AiError;
use switchback_domain::{
    LifeEventKind, LifeEventSeverity, PlanId, PlanPriority, SportCategory, WorkoutIntensity,
};
use switchback_engine::{
    MetricDelta, PeriodDeltas, PeriodSnapshot, SportVolumeSummary, TrainingComparisons,
};
use switchback_providers::ProviderError;

fn local_config(extras: &[(&str, &str)]) -> Arc<AppConfig> {
    let mut vars = BTreeMap::new();
    vars.insert("APP_ENV".to_owned(), "local".to_owned());
    vars.insert("DEV_AUTH_BYPASS".to_owned(), "true".to_owned());
    for (k, v) in extras {
        vars.insert((*k).to_owned(), (*v).to_owned());
    }
    Arc::new(AppConfig::from_map(&vars).unwrap())
}

#[tokio::test]
async fn test_reject_all_cron_verifier_and_probe_error_mappers() {
    let verifier = RejectAllCronVerifier;
    assert!(matches!(
        verifier.verify_cron_token(Some("Bearer tok")).await,
        Err(AppError::Unauthorized(_))
    ));

    let d1 = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
    let d2 = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    let provider_errors = [
        ProviderError::Unauthorized {
            message: "bad".into(),
        },
        ProviderError::RateLimited {
            retry_after_secs: Some(5),
        },
        ProviderError::UpstreamStatus {
            status: 500,
            endpoint: "ep".into(),
            body_snippet: "e".into(),
        },
        ProviderError::NotFound {
            resource: "r".into(),
        },
        ProviderError::Transport {
            message: "t".into(),
        },
        ProviderError::PayloadTooLarge {
            endpoint: "ep".into(),
            limit_bytes: 1,
        },
        ProviderError::Decode {
            endpoint: "ep".into(),
            message: "d".into(),
        },
        ProviderError::InvalidConfig { reason: "c".into() },
        ProviderError::SsrfRejected { reason: "u".into() },
        ProviderError::InvalidDateRange {
            start_date: d1,
            end_date: d2,
            reason: "r".into(),
        },
    ];
    for err in provider_errors {
        assert!(matches!(
            map_provider_probe_error("Garmin", &err),
            AuthError::BadGateway(_)
        ));
    }

    let ai_errors = [
        AiError::Unauthorized("u".into()),
        AiError::RateLimited {
            retry_after_secs: None,
        },
        AiError::Overloaded("o".into()),
        AiError::Timeout("t".into()),
        AiError::Transport("tr".into()),
        AiError::BadRequest("b".into()),
        AiError::InvalidResponse("i".into()),
        AiError::SsrfRejected("s".into()),
        AiError::BudgetExceeded {
            requested_micro_usd: 2,
            limit_micro_usd: 1,
        },
    ];
    for err in ai_errors {
        assert!(matches!(
            map_ai_probe_error("AI", &err),
            AuthError::BadGateway(_)
        ));
    }
}

#[test]
fn test_map_proposals_err_covers_all_variants() {
    assert!(matches!(
        map_proposals_err(ProposalsError::NotFound("n".into())),
        CoachError::NotFound(_)
    ));
    assert!(matches!(
        map_proposals_err(ProposalsError::Conflict("c".into())),
        CoachError::Conflict(_)
    ));
    assert!(matches!(
        map_proposals_err(ProposalsError::validation("f", "c", "m")),
        CoachError::Validation { .. }
    ));
    assert!(matches!(
        map_proposals_err(ProposalsError::Storage(
            crate::firestore::FirestoreError::Codec("x".into())
        )),
        CoachError::Storage(_)
    ));
    assert!(matches!(
        map_proposals_err(ProposalsError::Internal(anyhow::anyhow!("boom"))),
        CoachError::Internal(_)
    ));
}

#[test]
fn test_build_coach_proposal_diff_with_and_without_workout() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
    let workout = PlannedWorkout {
        id: switchback_domain::WorkoutId::new("w-1").unwrap(),
        plan_id: PlanId::new("p-1").unwrap(),
        plan_priority: PlanPriority::Primary,
        date: now.date_naive(),
        sort_order: 0,
        title: "Tempo".into(),
        description: String::new(),
        sport_category: switchback_domain::SportCategory::Running,
        workout_type: switchback_domain::WorkoutType::Tempo,
        intensity: WorkoutIntensity::Tempo,
        status: WorkoutStatus::Scheduled,
        planned_duration_sec: 3_600,
        planned_distance_m: None,
        planned_tss: 60.0,
        matched_activity_id: None,
        actual_duration_sec: None,
        actual_tss: None,
        adherence_score: None,
        modified_by_proposal_id: None,
        created_at: now,
        updated_at: now,
    };
    let diff = build_coach_proposal_diff(
        0,
        ProposalDiffInput {
            operation: ProposalDiffOp::ModifySession,
            plan_id: PlanId::new("p-1").unwrap(),
            session_id: Some(workout.id.clone()),
            target_date: None,
            title: None,
            intensity: None,
            planned_duration_min: None,
            planned_load: Some(40.0),
            summary: "Ease load".into(),
        },
        PlanPriority::Primary,
        Some(&workout),
    );
    assert_eq!(diff.diff_id, "diff-1");
    assert!(diff.before.is_some());
    assert!(diff.after.unwrap().contains("40.0"));

    let skip_diff = build_coach_proposal_diff(
        1,
        ProposalDiffInput {
            operation: ProposalDiffOp::SkipSession,
            plan_id: PlanId::new("p-1").unwrap(),
            session_id: None,
            target_date: Some("2027-01-01".into()),
            title: None,
            intensity: None,
            planned_duration_min: None,
            planned_load: None,
            summary: "Skip".into(),
        },
        PlanPriority::Supporting,
        None,
    );
    assert!(skip_diff.before.is_none());
    assert!(skip_diff.after.unwrap().contains("Rest / Skipped Session"));
}

#[test]
fn test_build_repositories_and_verifiers_cover_memory_firestore_and_errors() {
    let mem_cfg = local_config(&[]);
    assert!(build_repositories(&mem_cfg).is_ok());
    assert!(build_token_verifier(&mem_cfg).is_ok());
    assert!(build_cron_verifier(&mem_cfg).is_ok());

    let fs_cfg = local_config(&[
        ("STORAGE_MODE", "firestore"),
        ("GCP_PROJECT_ID", "demo-proj"),
        ("FIRESTORE_EMULATOR_HOST", "127.0.0.1:8080"),
    ]);
    assert!(build_repositories(&fs_cfg).is_ok());

    let mut no_proj = (*mem_cfg).clone();
    no_proj.storage_mode = StorageMode::Firestore;
    no_proj.gcp_project_id = None;
    assert!(build_repositories(&no_proj).is_err());

    let mut no_fb = (*mem_cfg).clone();
    no_fb.dev_auth_bypass = false;
    no_fb.firebase_project_id = None;
    assert!(build_token_verifier(&no_fb).is_err());

    let mut with_fb = (*mem_cfg).clone();
    with_fb.dev_auth_bypass = false;
    with_fb.firebase_project_id = Some("demo-proj".into());
    with_fb.firebase_auth_emulator_host = Some("127.0.0.1:9099".into());
    assert!(build_token_verifier(&with_fb).is_ok());

    let mut with_cron = (*mem_cfg).clone();
    with_cron.cron_oidc_audience = Some("https://api.example.com".into());
    with_cron.cron_service_account_email = Some("cron@example.iam.gserviceaccount.com".into());
    assert!(build_cron_verifier(&with_cron).is_ok());
}

#[test]
fn test_llm_route_helpers_cover_explicit_model_and_missing_keys() {
    let cfg = local_config(&[]);
    assert!(
        select_llm_route(&LlmRouteRequest {
            role: AiRoutingRole::Chat,
            has_gemini: false,
            has_openrouter: false,
            config: &cfg,
            user_pref: LlmProviderPreference::Auto,
            user_model_override: None,
        })
        .is_err()
    );
    assert!(
        select_route_for_explicit_model(
            "m",
            false,
            false,
            [ProviderId::Gemini, ProviderId::Openrouter]
        )
        .is_err()
    );
    assert_eq!(
        default_model_for_provider(AiRoutingRole::Planning, ProviderId::GarminPersonalApi),
        DEFAULT_OPENROUTER_MODEL
    );
    assert_eq!(
        default_model_for_provider(AiRoutingRole::FallbackTriage, ProviderId::GarminPersonalApi),
        DEFAULT_OPENROUTER_TRIAGE_MODEL
    );
    assert!(
        build_llm_provider(
            &cfg,
            &SelectedRoute {
                provider: ProviderId::GarminPersonalApi,
                model: "m".into()
            },
            None,
            None,
        )
        .is_err()
    );
    assert!(
        build_llm_provider(
            &cfg,
            &SelectedRoute {
                provider: ProviderId::Gemini,
                model: "m".into()
            },
            None,
            None,
        )
        .is_err()
    );
    assert!(
        build_llm_provider(
            &cfg,
            &SelectedRoute {
                provider: ProviderId::Openrouter,
                model: "m".into()
            },
            None,
            None,
        )
        .is_err()
    );
    assert_eq!(cfg.app_env, AppEnv::Local);
}

#[tokio::test]
async fn test_build_app_state_and_cross_slice_adapters_execute_cleanly() {
    let cfg = local_config(&[]);
    let state = build_app_state(Arc::clone(&cfg), CancellationToken::new())
        .await
        .unwrap();
    let uid = UserId::new("dev-athlete-001").unwrap();
    let today = state.clock.now_utc().date_naive();

    let tools = CoachToolsAdapter {
        auth: Arc::clone(&state.auth_service),
        readiness: Arc::clone(&state.readiness_service),
        telemetry: Arc::clone(&state.telemetry_service),
        plans: Arc::clone(&state.plans_service),
        plans_repo: Arc::new(MockPlansRepo::new()),
        proposals: Arc::clone(&state.proposals_service),
        clock: Arc::clone(&state.clock),
    };
    let ctx = tools.get_user_context(&uid).await.unwrap();
    assert!(!ctx.timezone.is_empty());
    assert!(tools.get_readiness_summary(&uid, None).await.is_ok());
    assert!(tools.list_recent_activities(&uid, 5, None).await.is_ok());
    assert!(tools.get_active_plans(&uid, None).await.is_ok());
    assert!(
        tools
            .get_unified_schedule(&uid, &today.to_string(), &today.to_string())
            .await
            .is_ok()
    );

    let triage = ReadinessTriageAdapter {
        plans_repo: Arc::new(MockPlansRepo::new()),
        proposals: Arc::clone(&state.proposals_service),
        ai_mode: AiMode::Mock,
        clock: Arc::clone(&state.clock),
    };
    let mild_event = LifeEvent {
        id: switchback_domain::LifeEventId::new("evt-mild").unwrap(),
        kind: LifeEventKind::Travel,
        severity: LifeEventSeverity::Low,
        title: "Flight".into(),
        start_date: today,
        end_date: today,
        notes: String::new(),
        impact_tags: Vec::new(),
        active: true,
        triggered_proposal_id: None,
        created_at: state.clock.now_utc(),
        updated_at: state.clock.now_utc(),
    };
    let overview = state
        .readiness_service
        .get_overview(&uid, &OverviewQuery::default())
        .await
        .unwrap();
    assert!(
        triage
            .evaluate_life_event(&uid, &mild_event, &overview)
            .await
            .unwrap()
            .is_none()
    );

    let esc = ProposalEscalationAdapter {
        coach_slot: Arc::new(OnceLock::new()),
    };
    let sample_prop = Proposal {
        id: ProposalId::new("p-esc").unwrap(),
        status: ProposalStatus::Pending,
        trigger: ProposalTrigger::Coach,
        decision_layer: DecisionLayer::Mock,
        recommended_action: RecommendedAction::KeepPlan,
        title: "T".into(),
        situational_brief: "B".into(),
        rationale: "R".into(),
        overtraining_risk: 0.1,
        missed_key_session: 0.1,
        schedule_conflict: 0.1,
        confidence: 0.9,
        affected_plan_ids: Vec::new(),
        diffs: Vec::new(),
        sync_job_id: None,
        life_event_id: None,
        conversation_id: None,
        idempotency_token: "tok-esc".into(),
        decision_note: None,
        decided_at: None,
        expires_at: state.clock.now_utc() + chrono::Duration::hours(24),
        version: 1,
        created_at: state.clock.now_utc(),
        updated_at: state.clock.now_utc(),
    };
    assert!(matches!(
        esc.ensure_escalation_conversation(&uid, &sample_prop, None)
            .await,
        Err(ProposalsError::Internal(_))
    ));
}

#[test]
fn test_map_fit_provider_error_covers_client_and_rate_limit_variants() {
    let d1 = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
    let d2 = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    let cases = [
        (
            ProviderError::NotFound {
                resource: "fit".into(),
            },
            "not_found",
        ),
        (
            ProviderError::Unauthorized {
                message: "401".into(),
            },
            "bad_request",
        ),
        (
            ProviderError::InvalidConfig {
                reason: "bad".into(),
            },
            "bad_request",
        ),
        (
            ProviderError::InvalidDateRange {
                start_date: d1,
                end_date: d2,
                reason: "inv".into(),
            },
            "bad_request",
        ),
    ];
    for (err, expected) in cases {
        let mapped = map_fit_provider_error(&err);
        if expected == "not_found" {
            assert!(matches!(mapped, TelemetryError::NotFound(_)));
        } else {
            assert!(matches!(mapped, TelemetryError::BadRequest(_)));
        }
    }
    assert!(matches!(
        map_fit_provider_error(&ProviderError::RateLimited {
            retry_after_secs: Some(42)
        }),
        TelemetryError::RateLimited {
            retry_after_secs: 42
        }
    ));
    assert!(matches!(
        map_fit_provider_error(&ProviderError::RateLimited {
            retry_after_secs: None
        }),
        TelemetryError::RateLimited {
            retry_after_secs: 60
        }
    ));
}

#[test]
fn test_map_fit_provider_error_covers_upstream_bad_gateway_variants() {
    for err in [
        ProviderError::SsrfRejected {
            reason: "blocked".into(),
        },
        ProviderError::Transport {
            message: "timeout".into(),
        },
        ProviderError::UpstreamStatus {
            status: 503,
            endpoint: "fit".into(),
            body_snippet: String::new(),
        },
        ProviderError::PayloadTooLarge {
            endpoint: "fit".into(),
            limit_bytes: 10,
        },
        ProviderError::Decode {
            endpoint: "fit".into(),
            message: "bad".into(),
        },
    ] {
        assert!(matches!(
            map_fit_provider_error(&err),
            TelemetryError::BadGateway(_)
        ));
    }
}

#[tokio::test]
async fn test_fit_provider_adapter_mock_and_missing_garmin_key_and_backfill_adapter() {
    let cfg = local_config(&[]);
    let state = build_app_state(Arc::clone(&cfg), CancellationToken::new())
        .await
        .unwrap();
    let uid = UserId::new("dev-athlete-001").unwrap();
    let now = state.clock.now_utc();
    let today = now.date_naive();

    let factory = build_provider_factory(&cfg, &state.clock);
    let mock_adapter = TelemetryFitProviderAdapter {
        auth: Arc::clone(&state.auth_service),
        provider_factory: Arc::clone(&factory),
        provider_mode: ProviderMode::Mock,
    };
    let sample_act = Activity {
        id: switchback_domain::ActivityId::new("mock__20261201_run").unwrap(),
        source: switchback_domain::ActivitySource::Mock,
        provider_activity_id: "20261201_run".to_owned(),
        dedup_fingerprint: "fp-mock".to_owned(),
        name: "Easy Run".to_owned(),
        sport_category: SportCategory::Running,
        provider_activity_type: "running".to_owned(),
        start_time: now,
        end_time: None,
        local_date: today,
        duration_sec: 1_800,
        moving_time_sec: None,
        distance_m: Some(5_000.0),
        elevation_gain_m: Some(25.0),
        avg_hr_bpm: Some(145),
        max_hr_bpm: Some(165),
        avg_power_w: None,
        normalized_power_w: None,
        max_power_w: None,
        avg_pace_sec_per_km: Some(360.0),
        avg_swim_pace_sec_per_100m: None,
        avg_cadence: None,
        calories: None,
        training_load: Some(45.0),
        intensity_factor: None,
        tss_source: switchback_domain::TssSource::Hr,
        strength_volume_kg: None,
        strength_sets: None,
        hr_zones_sec: Vec::new(),
        power_zones_sec: None,
        laps: Vec::new(),
        matched_plan_id: None,
        matched_workout_id: None,
        adherence_status: switchback_domain::AdherenceStatus::Unlinked,
        adherence_score: None,
        fit_parsed: false,
        stream_chunk_count: 0,
        stream_sample_count: 0,
        user_notes: None,
        perceived_exertion: None,
        created_at: now,
        updated_at: now,
    };
    let zip_bytes = mock_adapter
        .download_activity_fit_zip(&uid, &sample_act)
        .await
        .unwrap();
    assert!(zip_bytes.starts_with(b"PK\x03\x04"));

    let garmin_adapter = TelemetryFitProviderAdapter {
        auth: Arc::clone(&state.auth_service),
        provider_factory: factory,
        provider_mode: ProviderMode::Garmin,
    };
    assert!(matches!(
        garmin_adapter
            .download_activity_fit_zip(&uid, &sample_act)
            .await,
        Err(TelemetryError::BadRequest(_))
    ));

    let user_dir = SyncUserDirAdapter {
        auth: Arc::clone(&state.auth_service),
    };
    let bf = BackfillState {
        horizon_days: 365,
        status: switchback_domain::BackfillStatus::InProgress,
        backfill_target_date: today - chrono::Duration::days(364),
        backfill_cursor_date: Some(today - chrono::Duration::days(42)),
        background_assist: true,
        chunks_completed: 1,
        chunks_total: 6,
        activities_imported: 10,
        wellness_days_imported: 30,
        earliest_synced_date: Some(today - chrono::Duration::days(41)),
        updated_at: now,
    };
    user_dir
        .update_backfill_state(&uid, Some(&bf), now)
        .await
        .unwrap();
    let updated_user = user_dir.get_user(&uid).await.unwrap().unwrap();
    assert_eq!(updated_user.backfill, Some(bf));
}

fn sample_full_snapshot(label: &str, start_y: i32) -> PeriodSnapshot {
    let all_sports: Vec<SportVolumeSummary> = SportCategory::ALL
        .iter()
        .map(|&sport| SportVolumeSummary {
            sport,
            sessions: 120,
            duration_sec: 360_000,
            distance_m: 1_234_567.8,
            elevation_gain_m: 12_345.6,
            total_tss: 8_765.4,
        })
        .collect();
    PeriodSnapshot {
        label: label.to_owned(),
        start_date: NaiveDate::from_ymd_opt(start_y, 1, 1).unwrap(),
        end_date: NaiveDate::from_ymd_opt(start_y, 12, 31).unwrap(),
        has_data: true,
        total_sessions: 720,
        total_duration_sec: 2_160_000,
        total_distance_m: 7_407_406.8,
        total_elevation_gain_m: 74_073.6,
        load: switchback_engine::PeriodLoadMetrics {
            total_tss: 52_592.4,
            avg_ctl: Some(72.345),
            end_ctl: Some(78.912),
            active_days: 310,
        },
        by_sport: all_sports,
        wellness: switchback_engine::PeriodWellnessAverages {
            avg_hrv_ms: Some(61.234),
            avg_rhr_bpm: Some(49.567),
            avg_sleep_sec: Some(27_000.0),
            avg_sleep_score: Some(84.2),
            avg_vo2_max_running: Some(58.4),
            avg_vo2_max_cycling: Some(62.1),
            wellness_days: 365,
        },
        benchmarks: switchback_engine::PeriodBenchmarks {
            best_vdot: Some(55.67),
            best_ftp_watts: Some(295),
            best_css_sec_per_100m: Some(92.45),
        },
    }
}

fn sample_full_deltas() -> PeriodDeltas {
    let d = MetricDelta {
        current: Some(120.5),
        baseline: Some(100.0),
        abs: Some(20.5),
        pct: Some(20.5),
    };
    PeriodDeltas {
        sessions: d,
        duration_sec: d,
        distance_m: d,
        elevation_gain_m: d,
        total_tss: d,
        avg_ctl: d,
        end_ctl: d,
        active_days: d,
        avg_hrv_ms: d,
        avg_rhr_bpm: d,
        avg_sleep_sec: d,
        avg_sleep_score: d,
        avg_vo2_max_running: d,
        avg_vo2_max_cycling: d,
        best_vdot: d,
        best_ftp_watts: d,
        best_css_sec_per_100m: d,
    }
}

#[test]
fn test_format_compact_comparisons_stays_within_3600_chars_for_5y_6_sports() {
    let as_of = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
    let deltas = sample_full_deltas();
    let report = TrainingComparisons {
        as_of_date: as_of,
        years: 5,
        sport: None,
        coverage: switchback_engine::HistoryCoverage {
            earliest_activity_date: Some(NaiveDate::from_ymd_opt(2022, 1, 1).unwrap()),
            earliest_wellness_date: Some(NaiveDate::from_ymd_opt(2022, 1, 1).unwrap()),
            total_activities: 3_600,
            total_wellness_days: 1_826,
            years_covered: vec![2027, 2026, 2025, 2024, 2023],
        },
        mom: switchback_engine::MomComparison {
            current: sample_full_snapshot("2027-01 MTD", 2027),
            previous_month: sample_full_snapshot("2026-12 MTD", 2026),
            prior_year_month: sample_full_snapshot("2026-01 MTD", 2026),
            vs_previous_month: deltas,
            vs_prior_year_month: deltas,
        },
        ytd: switchback_engine::YtdComparison {
            series: (2023..=2027)
                .rev()
                .map(|y| sample_full_snapshot(&format!("{y} YTD"), y))
                .collect(),
            vs_prior_year: Some(deltas),
        },
        calendar_years: (2023..=2027)
            .rev()
            .map(|y| sample_full_snapshot(&y.to_string(), y))
            .collect(),
    };

    let compact = format_compact_comparisons(&report);
    let encoded = serde_json::to_string(&compact).unwrap();
    assert!(
        encoded.chars().count() <= MAX_COMPACT_COMPARISONS_CHARS,
        "compact rollup exceeded budget: {} chars",
        encoded.chars().count()
    );
    assert_eq!(compact["as_of"], "2027-01-02");
    assert_eq!(compact["cov"]["acts"], 3_600);
}

#[tokio::test]
async fn test_coach_tools_adapter_digest_and_compact_comparisons() {
    let cfg = local_config(&[]);
    let state = build_app_state(Arc::clone(&cfg), CancellationToken::new())
        .await
        .unwrap();
    let uid = UserId::new("dev-athlete-001").unwrap();
    let tools = CoachToolsAdapter {
        auth: Arc::clone(&state.auth_service),
        readiness: Arc::clone(&state.readiness_service),
        telemetry: Arc::clone(&state.telemetry_service),
        plans: Arc::clone(&state.plans_service),
        plans_repo: Arc::new(MockPlansRepo::new()),
        proposals: Arc::clone(&state.proposals_service),
        clock: Arc::clone(&state.clock),
    };
    let ctx = tools.get_user_context(&uid).await.unwrap();
    assert!(ctx.training_history_digest.is_some());
    assert!(
        ctx.training_history_digest
            .as_deref()
            .unwrap()
            .contains("Coverage:")
    );

    let rollup = tools
        .get_training_comparisons(&uid, None, Some(3), None)
        .await
        .unwrap();
    let encoded = serde_json::to_string(&rollup).unwrap();
    assert!(encoded.chars().count() <= MAX_COMPACT_COMPARISONS_CHARS);
    assert!(rollup["cov"]["acts"].as_u64().unwrap_or(0) > 0);
    assert!(matches!(
        tools
            .get_training_comparisons(&uid, None, Some(3), Some("quidditch"))
            .await,
        Err(CoachError::BadRequest(_))
    ));
}
