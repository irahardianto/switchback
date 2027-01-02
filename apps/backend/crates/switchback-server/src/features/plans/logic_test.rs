use super::*;
use chrono::TimeZone;
use switchback_domain::{
    ActivityId, ActivitySource, AdherenceStatus, BenchmarkConfidence, BenchmarkMethod, PlanId,
    PlanPhase, TssSource,
};

fn base_plan(now: DateTime<Utc>) -> TrainingPlan {
    TrainingPlan {
        id: PlanId::new("plan-1").unwrap(),
        title: "HM Plan".into(),
        description: String::new(),
        kind: PlanKind::DateBound,
        priority: PlanPriority::Primary,
        status: PlanStatus::Active,
        sports: vec![SportCategory::Running],
        start_date: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
        target_date: Some(NaiveDate::from_ymd_opt(2027, 1, 10).unwrap()),
        goal_metric: Some(GoalMetric {
            metric_type: "race_time_sec".into(),
            distance_label: Some("5K".into()),
            target_value: 1_300.0,
            unit: "sec".into(),
        }),
        weekly_target_hours: Some(6.0),
        weekly_target_load: Some(300.0),
        current_phase: PlanPhase::Build,
        progress_pct: 40.0,
        created_at: now,
        updated_at: now,
    }
}

fn base_workout(now: DateTime<Utc>, date: NaiveDate, status: WorkoutStatus) -> PlannedWorkout {
    PlannedWorkout {
        id: WorkoutId::new("w-1").unwrap(),
        plan_id: PlanId::new("plan-1").unwrap(),
        plan_priority: PlanPriority::Primary,
        date,
        sort_order: 0,
        title: "Easy Run".into(),
        description: String::new(),
        sport_category: SportCategory::Running,
        workout_type: WorkoutType::Easy,
        intensity: WorkoutIntensity::Easy,
        status,
        planned_duration_sec: 3_600,
        planned_distance_m: Some(10_000.0),
        planned_tss: 50.0,
        matched_activity_id: None,
        actual_duration_sec: None,
        actual_tss: None,
        adherence_score: None,
        modified_by_proposal_id: None,
        created_at: now,
        updated_at: now,
    }
}

fn sample_diff(op: ProposalDiffOp, after: Option<&str>) -> ProposalDiff {
    ProposalDiff {
        diff_id: "d1".into(),
        operation: op,
        plan_id: PlanId::new("plan-1").unwrap(),
        plan_priority: PlanPriority::Primary,
        session_id: Some(WorkoutId::new("w-1").unwrap()),
        before: None,
        after: after.map(str::to_owned),
        summary: "adjust".into(),
    }
}

fn sample_activity(now: DateTime<Utc>, date: NaiveDate, sport: SportCategory) -> Activity {
    Activity {
        id: ActivityId::new("a-1").unwrap(),
        source: ActivitySource::Mock,
        provider_activity_id: "p-1".into(),
        dedup_fingerprint: "fp".into(),
        name: "Session".into(),
        sport_category: sport,
        provider_activity_type: "running".into(),
        start_time: now,
        end_time: Some(now),
        local_date: date,
        duration_sec: 3_600,
        moving_time_sec: Some(3_600),
        distance_m: Some(10_000.0),
        elevation_gain_m: Some(50.0),
        avg_hr_bpm: Some(145),
        max_hr_bpm: Some(170),
        avg_power_w: None,
        normalized_power_w: None,
        max_power_w: None,
        avg_pace_sec_per_km: Some(300.0),
        avg_swim_pace_sec_per_100m: None,
        avg_cadence: None,
        calories: Some(600),
        training_load: Some(65.0),
        intensity_factor: Some(0.8),
        tss_source: TssSource::Estimated,
        strength_volume_kg: None,
        strength_sets: None,
        hr_zones_sec: vec![600, 2_400, 600, 0, 0],
        power_zones_sec: None,
        laps: Vec::new(),
        matched_plan_id: None,
        matched_workout_id: None,
        adherence_status: AdherenceStatus::Unlinked,
        adherence_score: None,
        fit_parsed: false,
        stream_chunk_count: 0,
        stream_sample_count: 0,
        user_notes: None,
        perceived_exertion: None,
        created_at: now,
        updated_at: now,
    }
}

#[test]
fn test_parsers_cover_valid_and_error_branches() {
    assert_eq!(parse_plan_kind("ongoing").unwrap(), PlanKind::Ongoing);
    assert!(parse_plan_kind("bad").is_err());
    assert_eq!(
        parse_plan_priority("supporting").unwrap(),
        PlanPriority::Supporting
    );
    assert!(parse_plan_priority("bad").is_err());
    assert_eq!(parse_plan_status("paused").unwrap(), PlanStatus::Paused);
    assert!(parse_plan_status("bad").is_err());
    assert_eq!(
        parse_sport_category("triathlon").unwrap(),
        SportCategory::Triathlon
    );
    assert!(parse_sport_category("bad").is_err());
    assert_eq!(
        parse_workout_intensity("vo2max").unwrap(),
        WorkoutIntensity::Vo2Max
    );
    assert!(parse_workout_intensity("bad").is_err());
    assert_eq!(
        parse_workout_status("planned").unwrap(),
        WorkoutStatus::Planned
    );
    assert_eq!(parse_workout_status("rest").unwrap(), WorkoutStatus::Rest);
    assert!(parse_workout_status("bad").is_err());
}

#[test]
fn test_validators_cover_bounds_and_goal_metrics() {
    assert!(validate_bounded_text("title", "Good Title", 1, 20, true).is_ok());
    assert!(validate_bounded_text("title", "   ", 1, 20, true).is_err());
    assert!(validate_bounded_text("title", "bad\nline", 1, 20, true).is_err());
    assert!(validate_weekly_hours(6.0).is_ok());
    assert!(validate_weekly_hours(0.1).is_err());
    assert!(validate_weekly_hours(f64::NAN).is_err());
    assert!(validate_weekly_load(200.0).is_ok());
    assert!(validate_weekly_load(5.0).is_err());

    let ok_goal = validate_goal_metric(GoalMetricDto {
        metric_type: "ftp_w".into(),
        distance_label: None,
        target_value: 280.0,
        unit: "W".into(),
    })
    .unwrap();
    assert!((ok_goal.target_value - 280.0).abs() < 1e-9);
    assert!(
        validate_goal_metric(GoalMetricDto {
            metric_type: " ".into(),
            distance_label: None,
            target_value: 1.0,
            unit: "W".into(),
        })
        .is_err()
    );
    assert!(
        validate_goal_metric(GoalMetricDto {
            metric_type: "ftp_w".into(),
            distance_label: None,
            target_value: -1.0,
            unit: "W".into(),
        })
        .is_err()
    );
}

#[test]
fn test_schedule_range_adherence_and_progress_calculations() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 6, 0, 0).unwrap();
    let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    let (s, e) = resolve_schedule_range(today, None, None).unwrap();
    assert_eq!((e - s).num_days(), 6);
    let (s2, e2) = resolve_schedule_range(today, Some("2026-12-20"), None).unwrap();
    assert_eq!((e2 - s2).num_days(), 6);
    assert!(resolve_schedule_range(today, Some("2026-12-20"), Some("2026-12-10")).is_err());
    assert!(resolve_schedule_range(today, Some("2026-01-01"), Some("2026-12-31")).is_err());

    let mut w_done = base_workout(now, today, WorkoutStatus::Completed);
    w_done.id = WorkoutId::new("w-done").unwrap();
    let mut w_part = base_workout(now, today, WorkoutStatus::Partial);
    w_part.id = WorkoutId::new("w-part").unwrap();
    w_part.adherence_score = Some(0.6);
    let mut w_rest = base_workout(now, today, WorkoutStatus::Rest);
    w_rest.id = WorkoutId::new("w-rest").unwrap();
    let mut w_future = base_workout(now, today + Duration::days(2), WorkoutStatus::Scheduled);
    w_future.id = WorkoutId::new("w-future").unwrap();
    let workouts = vec![w_done, w_part, w_rest, w_future];
    assert!((compute_adherence_pct(&workouts, today) - 100.0).abs() < 1e-9);
    assert!((compute_adherence_pct(&[], today) - 100.0).abs() < 1e-9);

    let date_plan = base_plan(now);
    assert!((compute_progress_pct(&date_plan, &workouts, today) - 75.0).abs() < 1e-9);
    let mut ongoing = date_plan;
    ongoing.kind = PlanKind::Ongoing;
    ongoing.target_date = None;
    assert!((compute_progress_pct(&ongoing, &[], today) - 40.0).abs() < 1e-9);
    assert!((compute_progress_pct(&ongoing, &workouts, today) - 100.0).abs() < 1e-9);
}

#[test]
fn test_diff_application_to_workout_covers_all_ops() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 6, 0, 0).unwrap();
    let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    let pid = ProposalId::new("prop-1").unwrap();
    let mut w = base_workout(now, today, WorkoutStatus::Scheduled);

    assert!(
        validate_proposal_diffs(&vec![
            sample_diff(ProposalDiffOp::SkipSession, None);
            MAX_PROPOSAL_DIFFS + 1
        ])
        .is_err()
    );
    assert!(validate_proposal_diffs(&[]).is_ok());

    let mut wrong_plan = sample_diff(ProposalDiffOp::SkipSession, None);
    wrong_plan.plan_id = PlanId::new("other").unwrap();
    assert!(matches!(
        apply_diff_to_workout(&mut w, &wrong_plan, &pid, now),
        Err(PlansError::Conflict(_))
    ));

    apply_diff_to_workout(
        &mut w,
        &sample_diff(
            ProposalDiffOp::ModifySession,
            Some(r#"{"title":"Updated","description":"Easy","intensity":"tempo","planned_duration_min":45,"planned_load":55.0,"date":"2027-01-02"}"#),
        ),
        &pid,
        now,
    )
    .unwrap();
    assert_eq!(w.title, "Updated");
    assert_eq!(w.intensity, WorkoutIntensity::Tempo);
    assert_eq!(w.planned_duration_sec, 2_700);
    assert_eq!(w.status, WorkoutStatus::Modified);

    apply_diff_to_workout(
        &mut w,
        &sample_diff(ProposalDiffOp::ScaleLoad, Some(r#"{"scale_factor":0.5}"#)),
        &pid,
        now,
    )
    .unwrap();
    assert!((w.planned_tss - 27.5).abs() < 1e-9);
    apply_diff_to_workout(
        &mut w,
        &sample_diff(
            ProposalDiffOp::ScaleLoad,
            Some(r#"{"planned_duration_sec":1200}"#),
        ),
        &pid,
        now,
    )
    .unwrap();
    assert_eq!(w.planned_duration_sec, 1_200);
    apply_diff_to_workout(
        &mut w,
        &sample_diff(ProposalDiffOp::SkipSession, None),
        &pid,
        now,
    )
    .unwrap();
    assert_eq!(w.status, WorkoutStatus::Skipped);
    assert!(
        apply_diff_to_workout(
            &mut w,
            &sample_diff(ProposalDiffOp::AddSession, None),
            &pid,
            now
        )
        .is_err()
    );
    assert!(
        apply_diff_to_workout(
            &mut w,
            &sample_diff(ProposalDiffOp::ModifySession, Some("{bad")),
            &pid,
            now
        )
        .is_err()
    );
}

#[test]
fn test_diff_application_to_plan_and_new_workout_builder() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 6, 0, 0).unwrap();
    let pid = ProposalId::new("prop-1").unwrap();
    let mut plan = base_plan(now);

    apply_diff_to_plan(
        &mut plan,
        &sample_diff(ProposalDiffOp::SkipSession, None),
        now,
    )
    .unwrap();
    apply_diff_to_plan(
        &mut plan,
        &sample_diff(ProposalDiffOp::ScaleLoad, Some(r#"{"scale_factor":0.8}"#)),
        now,
    )
    .unwrap();
    assert_eq!(plan.weekly_target_load, Some(240.0));
    apply_diff_to_plan(
        &mut plan,
        &sample_diff(
            ProposalDiffOp::ScaleLoad,
            Some(r#"{"weekly_target_load":260.0}"#),
        ),
        now,
    )
    .unwrap();
    assert_eq!(plan.weekly_target_load, Some(260.0));

    let added = build_new_workout_from_diff(
        &plan,
        &sample_diff(
            ProposalDiffOp::AddSession,
            Some(r#"{"date":"2027-01-03","sport":"cycling","intensity":"threshold","planned_duration_min":50,"planned_tss":60.0,"title":"Sweet Spot"}"#),
        ),
        &pid,
        now,
    )
    .unwrap();
    assert_eq!(added.sport_category, SportCategory::Cycling);
    assert_eq!(added.planned_duration_sec, 3_000);
    assert!(
        build_new_workout_from_diff(
            &plan,
            &sample_diff(ProposalDiffOp::AddSession, Some("{}")),
            &pid,
            now
        )
        .is_err()
    );
}

#[test]
fn test_plan_benchmarks_and_goal_alignment_variants() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 6, 0, 0).unwrap();
    let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    let plan = base_plan(now);
    let act = sample_activity(now, today, SportCategory::Running);
    let benchmarks = vec![
        Benchmark {
            id: "ftp-1".into(),
            recorded_date: today - Duration::days(20),
            sport_category: SportCategory::Cycling,
            metric_key: MetricKey::FtpW,
            value: 260.0,
            unit: "W".into(),
            confidence: BenchmarkConfidence::Medium,
            source_activity_id: None,
            plan_id: None,
            method: BenchmarkMethod::RollingStats,
            created_at: now,
            updated_at: now,
        },
        Benchmark {
            id: "ftp-2".into(),
            recorded_date: today,
            sport_category: SportCategory::Cycling,
            metric_key: MetricKey::FtpW,
            value: 275.0,
            unit: "W".into(),
            confidence: BenchmarkConfidence::High,
            source_activity_id: None,
            plan_id: None,
            method: BenchmarkMethod::RollingStats,
            created_at: now,
            updated_at: now,
        },
    ];
    let resp = compute_plan_benchmarks(&PlanBenchmarksInput {
        plan: &plan,
        activities: &[act],
        wellness: &[],
        latest_benchmarks: &benchmarks,
        today,
        computed_at: now,
    });
    assert!(
        resp.benchmarks
            .iter()
            .any(|b| b.label == "Estimated FTP" && b.trend_30d == Some(15.0))
    );

    let ftp_goal = GoalMetric {
        metric_type: "ftp_w".into(),
        distance_label: None,
        target_value: 270.0,
        unit: "W".into(),
    };
    let swim = switchback_engine::SwimmingBenchmarks {
        critical_swim_speed_sec_per_100m: Some(100.0),
        projected_400m_sec: None,
        projected_1500m_sec: None,
        projected_1900m_sec: None,
    };
    let (_, _, on_track) = compute_goal_alignment(Some(&ftp_goal), None, &swim, &benchmarks);
    assert_eq!(on_track, Some(true));
    let css_goal = GoalMetric {
        metric_type: "css_sec_per_100m".into(),
        distance_label: None,
        target_value: 98.0,
        unit: "sec/100m".into(),
    };
    assert_eq!(
        compute_goal_alignment(Some(&css_goal), None, &swim, &benchmarks).2,
        Some(false)
    );
    let wkg_goal = GoalMetric {
        metric_type: "w_per_kg".into(),
        distance_label: None,
        target_value: 4.0,
        unit: "W/kg".into(),
    };
    assert_eq!(
        compute_goal_alignment(Some(&wkg_goal), None, &swim, &benchmarks).0,
        None
    );
    let unknown_goal = GoalMetric {
        metric_type: "custom".into(),
        distance_label: None,
        target_value: 1.0,
        unit: "u".into(),
    };
    assert_eq!(
        compute_goal_alignment(Some(&unknown_goal), None, &swim, &benchmarks).0,
        None
    );
    assert_eq!(
        compute_goal_alignment(None, None, &swim, &benchmarks).0,
        None
    );
    assert_eq!(round_i64(f64::NAN), 0);
}
