use std::sync::Arc;

use switchback_domain::{RecommendedAction, RecoverySensitivity, WorkoutIntensity};

use super::*;
use crate::jev::fallback::LlmFallbackSystemOne;
use crate::jev::triage::{
    ChatIntent, ChatIntentInput, LifeEventSummary, PlanSafetyInput, ProposedSessionCheck,
    SyncTriageInput, classify_chat_intent, evaluate_sync_triage, verify_generated_plan_safety,
};
use crate::llm::tools::coach_tool_definitions;
use crate::llm::types::LlmMessage;

fn sample_triage_input(hrv_delta: f64, acwr: f64) -> SyncTriageInput {
    SyncTriageInput {
        date: "2026-12-31".to_owned(),
        readiness_score: 52.0,
        hrv_ms: Some(47.2),
        hrv_delta_pct: Some(hrv_delta),
        resting_hr_bpm: Some(55.0),
        resting_hr_delta_bpm: Some(4.8),
        sleep_duration_min: Some(318.0),
        sleep_debt_hours_7d: Some(4.6),
        ctl: 58.4,
        atl: 82.9,
        tsb: -24.5,
        acwr: Some(acwr),
        stress_avg: Some(42),
        body_battery_morning: Some(58),
        recovery_sensitivity: RecoverySensitivity::Balanced,
        missed_key_sessions_7d: 1,
        planned_sessions_today: Vec::new(),
        active_life_events: Vec::new(),
    }
}

#[tokio::test]
async fn test_mock_system_one_sync_triage_and_plan_safety() {
    let client = MockSystemOneClient::new();
    let triage = evaluate_sync_triage(&client, MOCK_JEV_MODEL, &sample_triage_input(-19.2, 1.42))
        .await
        .unwrap();
    assert_eq!(triage.decision_layer, DecisionLayer::Mock);
    assert!(triage.is_overtraining_flagged());
    assert_eq!(triage.recommended_action, RecommendedAction::DowngradeToday);

    let unsafe_plan = PlanSafetyInput {
        athlete_ctl: 50.0,
        athlete_atl: 60.0,
        prior_weekly_load: 300.0,
        proposed_weekly_load: 450.0,
        proposed_sessions: vec![
            ProposedSessionCheck {
                date: "2027-01-01".to_owned(),
                sport: "running".to_owned(),
                intensity: WorkoutIntensity::Threshold,
                duration_min: 60,
                planned_load: 75.0,
            },
            ProposedSessionCheck {
                date: "2027-01-02".to_owned(),
                sport: "running".to_owned(),
                intensity: WorkoutIntensity::Vo2Max,
                duration_min: 55,
                planned_load: 82.0,
            },
        ],
        active_life_events: vec![LifeEventSummary {
            kind: "illness".to_owned(),
            severity: "high".to_owned(),
            title: "Fever".to_owned(),
            notes: "Resting today".to_owned(),
        }],
    };
    let safety = verify_generated_plan_safety(&client, MOCK_JEV_MODEL, &unsafe_plan)
        .await
        .unwrap();
    assert!(!safety.is_safe);
    assert!(safety.needs_human_review);
    assert!(safety.dangerous_volume_spike >= 0.7);
    assert!(safety.unsafe_back_to_back_intensity >= 0.7);
}

#[tokio::test]
async fn test_mock_system_one_classifies_all_chat_intents() {
    let client = MockSystemOneClient::new();
    let cases = [
        ("What is my HRV and ACWR today?", ChatIntent::QaMetrics),
        ("Why did you suggest easy pace?", ChatIntent::ExplainWorkout),
        ("Can you swap today's session?", ChatIntent::AdjustPlan),
        (
            "Help me build a new plan for a marathon",
            ChatIntent::CreatePlan,
        ),
        ("Show me a glute activation drill", ChatIntent::FormCue),
        ("I caught a cold and had a flight", ChatIntent::LogEvent),
        ("Hey coach, good morning!", ChatIntent::General),
    ];
    for (text, expected) in cases {
        let res = classify_chat_intent(
            &client,
            MOCK_JEV_MODEL,
            &ChatIntentInput {
                user_message: text.to_owned(),
                has_active_proposal: false,
                has_active_plan: true,
                recent_assistant_topic: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(res.intent, expected, "unexpected intent for '{text}'");
    }
}

#[tokio::test]
async fn test_mock_llm_stream_emits_tool_calls_deltas_usage_and_done() {
    let llm = MockLlmProvider::new();
    let req = LlmRequest {
        model: None,
        system_prompt: None,
        messages: vec![LlmMessage::user(
            "Please swap today's threshold run and give me a glute drill.",
        )],
        tools: coach_tool_definitions(),
        temperature: Some(0.3),
        max_output_tokens: Some(512),
    };
    let mut rx = llm.stream_chat(req).await.unwrap();
    let mut tool_names_seen = Vec::new();
    let mut text = String::new();
    let mut saw_usage = false;
    let mut saw_done = false;
    while let Some(ev) = rx.recv().await {
        match ev.unwrap() {
            LlmStreamEvent::ToolCall(tc) => tool_names_seen.push(tc.name),
            LlmStreamEvent::Delta { text: chunk } => text.push_str(&chunk),
            LlmStreamEvent::Usage(_) => saw_usage = true,
            LlmStreamEvent::Done { .. } => saw_done = true,
        }
    }
    assert_eq!(
        tool_names_seen,
        vec![
            tool_names::PROPOSE_SCHEDULE_ADJUSTMENT,
            tool_names::LOOKUP_FORM_CUES
        ]
    );
    assert!(text.contains("Easy Zone 2"));
    assert!(saw_usage);
    assert!(saw_done);
}

#[tokio::test]
async fn test_llm_fallback_system_one_uses_mock_llm_json_mode() {
    let llm: Arc<dyn LlmProvider> = Arc::new(MockLlmProvider::new());
    let fallback = LlmFallbackSystemOne::new(llm);
    assert_eq!(fallback.decision_layer(), DecisionLayer::LlmFallback);

    let triage = evaluate_sync_triage(&fallback, "ignored", &sample_triage_input(-18.0, 1.4))
        .await
        .unwrap();
    assert_eq!(triage.decision_layer, DecisionLayer::LlmFallback);
    assert_eq!(triage.recommended_action, RecommendedAction::DowngradeToday);
    assert!(triage.overtraining_risk >= 0.7);
}
