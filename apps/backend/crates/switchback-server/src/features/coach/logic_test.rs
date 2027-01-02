use super::*;
use chrono::TimeZone;
use serde_json::json;

#[test]
fn test_coach_logic_field_validators() {
    assert_eq!(validate_optional_ref_id(None, "plan_id").unwrap(), None);
    assert_eq!(
        validate_optional_ref_id(Some("  "), "plan_id").unwrap(),
        None
    );
    assert_eq!(
        validate_optional_ref_id(Some("plan-1"), "plan_id")
            .unwrap()
            .as_deref(),
        Some("plan-1")
    );
    assert!(validate_optional_ref_id(Some("../bad"), "plan_id").is_err());

    assert_eq!(validate_client_message_id(None).unwrap(), None);
    assert_eq!(
        validate_client_message_id(Some("cm-1")).unwrap().as_deref(),
        Some("cm-1")
    );
    assert!(validate_client_message_id(Some(" ")).is_err());
    assert!(validate_client_message_id(Some("bad\nid")).is_err());

    assert_eq!(validate_optional_note(None, "note").unwrap(), None);
    assert_eq!(validate_optional_note(Some("  "), "note").unwrap(), None);
    assert_eq!(
        validate_optional_note(Some("ok"), "note")
            .unwrap()
            .as_deref(),
        Some("ok")
    );
    assert!(validate_optional_note(Some(&"x".repeat(501)), "note").is_err());
}

#[test]
fn test_coach_logic_provider_and_layer_helpers() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
    assert_eq!(current_month_key(now), "2026-12");
    assert!(should_escalate_to_planning_llm(CoachIntentWire::CreatePlan));
    assert!(!should_escalate_to_planning_llm(CoachIntentWire::GeneralQa));
    assert_eq!(
        decision_layer_str(DecisionLayer::Deterministic),
        "deterministic"
    );
    assert_eq!(decision_layer_str(DecisionLayer::Jev), "jev");
    assert_eq!(
        decision_layer_str(DecisionLayer::LlmFallback),
        "llm_fallback"
    );
    assert_eq!(decision_layer_str(DecisionLayer::Mock), "mock");
    assert_eq!(sanitize_provider_key("Gemini"), Some("gemini"));
    assert_eq!(sanitize_provider_key("jev"), Some("typesafe_jev"));
    assert_eq!(sanitize_provider_key("openrouter"), Some("openrouter"));
    assert_eq!(sanitize_provider_key("mock"), Some("mock"));
    assert_eq!(sanitize_provider_key("evil"), None);
    assert_eq!(
        build_message_preview("  one   two\nthree  "),
        "one two three"
    );
    assert_eq!(
        provider_counter_fields("gemini")["requests"],
        "by_provider.gemini.requests"
    );
}

#[test]
fn test_coach_logic_cursor_errors_and_record_mapping() {
    assert!(decode_conversation_cursor("").is_err());
    let bad_ver = URL_SAFE_NO_PAD.encode(br#"{"v":2,"sort":"2026-12-31T08:00:00Z","id":"c1"}"#);
    assert!(decode_conversation_cursor(&bad_ver).is_err());
    let bad_ts = URL_SAFE_NO_PAD.encode(br#"{"v":1,"sort":"nope","id":"c1"}"#);
    assert!(decode_conversation_cursor(&bad_ts).is_err());

    let bounded = bound_tool_summaries(vec![StoredToolCallSummary {
        tool_call_id: "tc-1".into(),
        tool_name: "get_readiness".into(),
        status: "other".into(),
        latency_ms: 10,
        args_summary: "a".repeat(500),
        result_summary: "r".repeat(500),
    }]);
    assert_eq!(bounded[0].status, "error");
    assert_eq!(bounded[0].args_summary.chars().count(), MAX_SUMMARY_CHARS);

    let ts = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
    let rec = MessageRecord {
        id: switchback_domain::MessageId::new("m1").unwrap(),
        conversation_id: ConversationId::new("c1").unwrap(),
        sequence: 1,
        role: MessageRole::Assistant,
        content: "Answer".into(),
        intent: Some("general_qa".into()),
        provider: Some("gemini".into()),
        model: Some("m".into()),
        decision_layer: Some("jev".into()),
        tool_calls_summary: vec![StoredToolCallSummary {
            tool_call_id: "tc-1".into(),
            tool_name: "t".into(),
            status: "ok".into(),
            latency_ms: 5,
            args_summary: "{}".into(),
            result_summary: "done".into(),
        }],
        embedded_cards: vec![StoredEmbeddedCard::FormCueCard {
            exercise_name: "Squat".into(),
            cues: vec!["brace".into()],
            youtube_search_url: switchback_ai::build_youtube_search_url("squat form").unwrap(),
        }],
        usage: Some(crate::features::coach::models::StoredMessageUsage {
            input_tokens: 10,
            output_tokens: 5,
            jev_calls: 1,
            estimated_cost_micro_usd: 100,
        }),
        correlation_id: "cid".into(),
        created_at: ts,
        updated_at: ts,
    };
    let dto = message_record_to_dto(&rec);
    assert_eq!(dto.tool_calls[0].status, "completed");
    assert_eq!(dto.form_cues.len(), 1);
    assert_eq!(dto.usage.unwrap().input_tokens, 10);

    let history = build_llm_history(std::slice::from_ref(&rec), "Follow up");
    assert_eq!(history.len(), 2);
}

#[test]
fn test_coach_logic_tool_arg_parsers_and_safety_input() {
    let cid = ConversationId::new("conv-1").unwrap();
    let adj = json!({
        "title": "Ease Week",
        "rationale": "High fatigue",
        "recommended_action": "downgrade_today",
        "diffs": [{
            "operation": "modify_session",
            "plan_id": "plan-1",
            "session_id": "w-1",
            "target_date": "2027-01-02",
            "title": "Easy Run",
            "intensity": "easy",
            "planned_duration_min": 40,
            "planned_load": 35.0,
            "summary": "Reduce load"
        }]
    });
    let parsed_adj = parse_propose_adjustment_args(&adj, &cid, DecisionLayer::LlmFallback).unwrap();
    assert_eq!(parsed_adj.diffs.len(), 1);
    assert_eq!(
        parsed_adj.recommended_action,
        RecommendedAction::DowngradeToday
    );

    let new_plan = json!({
        "title": "Base Build",
        "kind": "date_bound",
        "priority": "primary",
        "sports": ["running"],
        "start_date": "2027-01-01",
        "target_date": "2027-04-01",
        "weekly_target_hours": 5.5,
        "weekly_target_load": 250.0,
        "rationale": "Build aerobic base"
    });
    let parsed_plan = parse_propose_new_plan_args(&new_plan, &cid, DecisionLayer::Jev).unwrap();
    assert!(parsed_plan.new_plan.is_some());

    let ctx = CoachUserContext {
        active_life_events: vec![("travel".into(), "Flight".into())],
        athlete_ctl: f64::NAN,
        athlete_atl: 50.0,
        prior_weekly_load: 200.0,
        ..CoachUserContext::default()
    };
    let safety = build_plan_safety_input_from_proposal(&ctx, &parsed_adj, "2027-01-01");
    assert!((safety.athlete_ctl - 45.0).abs() < 1e-9);
    assert!((safety.proposed_weekly_load - 235.0).abs() < 1e-9);
    assert_eq!(
        summarize_tool_result("t", &json!({ "summary": "ok" })),
        "ok"
    );
    assert_eq!(
        summarize_tool_result("t", &json!({ "title": "Plan" })),
        "t: Plan"
    );
    assert_eq!(summarize_tool_result("t", &json!({})), "t completed");
    assert!(summarize_tool_args(&json!({ "k": 1 })).contains("\"k\":1"));
    assert!(tool_call_dedup_key("t", &json!({})).starts_with("t:"));

    let bad_plan = json!({
        "title": "Missing target",
        "kind": "date_bound",
        "priority": "primary",
        "sports": ["running"],
        "start_date": "2027-01-01",
        "rationale": "x"
    });
    assert!(parse_propose_new_plan_args(&bad_plan, &cid, DecisionLayer::Mock).is_err());
    assert!(parse_recommended_action("nope").is_err());
    assert!(opt_bounded_f64(&json!({ "x": 100.0 }), "x", 0.0, 10.0).is_err());
    assert_eq!(
        opt_bounded_f64(&json!({ "x": null }), "x", 0.0, 10.0).unwrap(),
        None
    );
}
