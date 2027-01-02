use super::*;
use crate::config::AppEnv;
use crate::features::coach::models::ProposalDiffInput;
use chrono::TimeZone;
use std::collections::BTreeMap;
use switchback_ai::AiError;
use switchback_domain::{LifeEventKind, LifeEventSeverity, WorkoutIntensity};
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
