use super::*;
use crate::firestore::StaticTokenProvider;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::IntoResponse as _;
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use chrono::TimeZone;
use serde_json::Value;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::net::TcpListener;

fn sample_conversation(ts: DateTime<Utc>, archived: bool) -> ConversationRecord {
    ConversationRecord {
        id: ConversationId::new("conv-10").unwrap(),
        title: "Race Taper".into(),
        proposal_id: Some(ProposalId::new("prop-1").unwrap()),
        plan_id: Some(PlanId::new("plan-1").unwrap()),
        archived,
        message_count: 2,
        last_sequence: 2,
        last_message_at: ts,
        last_intent: Some("taper".into()),
        last_message_preview: Some("Ease down".into()),
        active_plan_ids: vec!["plan-1".into()],
        total_input_tokens: 120,
        total_output_tokens: 80,
        total_cost_micro_usd: 500,
        created_at: ts,
        updated_at: ts,
    }
}

fn sample_message(ts: DateTime<Utc>, role: MessageRole) -> MessageRecord {
    MessageRecord {
        id: MessageId::new("msg-1").unwrap(),
        conversation_id: ConversationId::new("conv-10").unwrap(),
        sequence: 1,
        role,
        content: "Focus on sleep".into(),
        intent: Some("recovery".into()),
        provider: Some("gemini".into()),
        model: Some("gemini-3.5-flash".into()),
        decision_layer: Some("llm".into()),
        tool_calls_summary: vec![StoredToolCallSummary {
            tool_call_id: "tc-1".into(),
            tool_name: "get_readiness".into(),
            status: "ok".into(),
            latency_ms: 42,
            args_summary: "{}".into(),
            result_summary: "score=80".into(),
        }],
        embedded_cards: vec![
            StoredEmbeddedCard::ProposalCard {
                proposal_id: "prop-1".into(),
                headline: "Cut Tuesday".into(),
                status: "pending".into(),
                diff_summary: "-20 TSS".into(),
                proposal_json: Some("{}".into()),
            },
            StoredEmbeddedCard::FormCueCard {
                exercise_name: "RDL".into(),
                cues: vec!["hinge hips".into()],
                youtube_search_url: switchback_ai::build_youtube_search_url("rdl form").unwrap(),
            },
        ],
        usage: Some(StoredMessageUsage {
            input_tokens: 100,
            output_tokens: 50,
            jev_calls: 1,
            estimated_cost_micro_usd: 250,
        }),
        correlation_id: "cid-1".into(),
        created_at: ts,
        updated_at: ts,
    }
}

#[test]
fn test_coach_firestore_codecs_and_usage_increments() {
    let ts = Utc.with_ymd_and_hms(2026, 12, 31, 10, 0, 0).unwrap();
    let conv = sample_conversation(ts, false);
    let conv_doc = FirestoreDocument {
        name: "conv-10".into(),
        fields: encode_conversation(&conv),
    };
    let decoded_conv = decode_conversation(&conv_doc).unwrap();
    assert_eq!(decoded_conv.title, "Race Taper");
    assert_eq!(decoded_conv.active_plan_ids, vec!["plan-1"]);

    for role in [
        MessageRole::User,
        MessageRole::Assistant,
        MessageRole::System,
        MessageRole::Tool,
    ] {
        let msg = sample_message(ts, role);
        let decoded = decode_message(
            &conv.id,
            &FirestoreDocument {
                name: "msg-1".into(),
                fields: encode_message(&msg),
            },
        )
        .unwrap();
        assert_eq!(decoded.role, role);
        assert_eq!(decoded.tool_calls_summary.len(), 1);
        assert_eq!(decoded.embedded_cards.len(), 2);
        assert_eq!(decoded.usage.unwrap().jev_calls, 1);
    }

    let (patch_fields, mask) =
        build_conversation_append_patch(&conv, &sample_message(ts, MessageRole::Assistant), "prev");
    assert!(mask.iter().any(|k| k == "last_intent"));
    assert!(mask.iter().any(|k| k == "total_cost_micro_usd"));
    assert_eq!(patch_fields["total_cost_micro_usd"], FsValue::Integer(750));

    let inc = build_usage_increments(&UsageDelta {
        provider: Some("openrouter".into()),
        llm_requests: 1,
        llm_input_tokens: 10,
        llm_output_tokens: 20,
        llm_cost_micro_usd: 30,
        jev_requests: 2,
        jev_input_tokens: 5,
        jev_output_tokens: 5,
        jev_cost_micro_usd: 10,
        sync_manual_count: 1,
        sync_cron_count: 0,
        sync_provider_requests: 3,
        fit_files_parsed: 1,
        proposals_generated: 1,
    });
    assert!(
        inc.iter()
            .any(|(k, v)| k == "sync_provider_requests" && *v == 3)
    );
    assert!(
        inc.iter()
            .any(|(k, v)| k == "by_provider.openrouter.requests" && *v == 3)
    );
    assert_eq!(extract_doc_id("a/b/msg-9"), Some("msg-9"));
    assert_eq!(extract_doc_id("a/b/"), None);
}

fn build_coach_crud_router(ts: DateTime<Utc>) -> Router {
    let conv_fields =
        crate::firestore::encode_fields(&encode_conversation(&sample_conversation(ts, false)))
            .unwrap();
    let conv_fields_q = conv_fields.clone();
    let msg_fields =
        crate::firestore::encode_fields(&encode_message(&sample_message(ts, MessageRole::User)))
            .unwrap();
    let list_calls = Arc::new(AtomicUsize::new(0));
    let prefix = "/v1/projects/p/databases/(default)/documents";

    Router::new()
        .route(
            &format!("{prefix}/users/u1:runQuery"),
            post(move || {
                let c = conv_fields_q.clone();
                async move {
                    Json(json!([
                        { "document": { "name": "c1", "fields": c["fields"] } },
                        { "document": { "name": "c2", "fields": c["fields"] } }
                    ]))
                }
            }),
        )
        .route(
            &format!("{prefix}/users/u1/coach_conversations/conv-10:runQuery"),
            post(move || {
                let m = msg_fields.clone();
                async move { Json(json!([{ "document": { "name": "m1", "fields": m["fields"] } }])) }
            }),
        )
        .route(
            &format!("{prefix}/users/u1/coach_conversations/{{cid}}"),
            get(move |Path(cid): Path<String>| {
                let c = conv_fields.clone();
                async move {
                    if cid == "missing" {
                        return (StatusCode::NOT_FOUND, Json(json!({}))).into_response();
                    }
                    Json(json!({ "name": format!("conv/{cid}"), "fields": c["fields"] }))
                        .into_response()
                }
            })
            .merge(patch(|Json(body): Json<Value>| async move {
                Json(json!({ "name": "conv-10", "fields": body["fields"] }))
            }))
            .merge(delete(|| async { StatusCode::OK })),
        )
        .route(
            &format!("{prefix}/users/u1/coach_conversations/conv-10/messages"),
            get(move || {
                let call = list_calls.fetch_add(1, Ordering::SeqCst);
                async move {
                    if call == 0 {
                        Json(json!({ "documents": [{ "name": "users/u1/coach_conversations/conv-10/messages/msg-1", "fields": {} }] }))
                    } else {
                        Json(json!({ "documents": [] }))
                    }
                }
            }),
        )
        .route(&format!("{prefix}:commit"), post(|| async { Json(json!({})) }))
}

#[tokio::test]
async fn test_firestore_coach_repo_list_crud_and_cascade_delete() {
    let ts = Utc.with_ymd_and_hms(2026, 12, 31, 10, 0, 0).unwrap();
    let prefix = "/v1/projects/p/databases/(default)/documents";
    let app = build_coach_crud_router(ts);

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
    let repo = FirestoreCoachRepo::new(client);
    let uid = UserId::new("u1").unwrap();
    let cid = ConversationId::new("conv-10").unwrap();
    let missing = ConversationId::new("missing").unwrap();

    let page = repo
        .list_conversations(&uid, 1, Some((ts, "c0".into())))
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    assert!(page.has_more);
    assert!(page.next_cursor.is_some());

    repo.create_conversation(&uid, &sample_conversation(ts, false))
        .await
        .unwrap();
    assert!(
        repo.get_conversation(&uid, &missing)
            .await
            .unwrap()
            .is_none()
    );
    let renamed = repo
        .rename_conversation(&uid, &cid, "New Title", ts)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(renamed.title, "New Title");
    assert!(
        repo.rename_conversation(&uid, &missing, "No", ts)
            .await
            .unwrap()
            .is_none()
    );

    let msgs = repo.list_messages(&uid, &cid, 10).await.unwrap();
    assert_eq!(msgs.len(), 1);
    assert!(!repo.delete_conversation(&uid, &missing).await.unwrap());
    assert!(repo.delete_conversation(&uid, &cid).await.unwrap());
    handle.abort();
}

#[tokio::test]
async fn test_firestore_coach_repo_append_message_not_found_and_archived() {
    let prefix = "/v1/projects/p/databases/(default)/documents";
    let app = Router::new()
        .route(
            &format!("{prefix}:beginTransaction"),
            post(|| async { Json(json!({ "transaction": "tx-1" })) }),
        )
        .route(
            &format!("{prefix}:rollback"),
            post(|| async { Json(json!({})) }),
        )
        .route(
            &format!("{prefix}:batchGet"),
            post(|Json(body): Json<Value>| async move {
                let path = body["documents"][0].as_str().unwrap_or_default();
                if path.ends_with("archived") {
                    Json(json!([{
                        "found": {
                            "name": path,
                            "fields": {
                                "id": { "stringValue": "archived" },
                                "archived": { "booleanValue": true },
                                "created_at": { "timestampValue": "2026-12-31T10:00:00Z" }
                            }
                        }
                    }]))
                } else {
                    Json(json!([{ "missing": path }]))
                }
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
    let repo = FirestoreCoachRepo::new(client);
    let uid = UserId::new("u1").unwrap();
    let input = AppendMessageInput {
        id: MessageId::new("m1").unwrap(),
        role: MessageRole::User,
        content: "Hi".into(),
        intent: None,
        provider: None,
        model: None,
        decision_layer: None,
        tool_calls_summary: Vec::new(),
        embedded_cards: Vec::new(),
        usage: None,
        correlation_id: "c1".into(),
        created_at: Utc::now(),
        last_message_preview: None,
    };
    let miss_err = repo
        .append_message(
            &uid,
            &ConversationId::new("missing").unwrap(),
            input.clone(),
        )
        .await
        .unwrap_err();
    assert!(matches!(miss_err, CoachError::NotFound(_)));
    let arch_err = repo
        .append_message(&uid, &ConversationId::new("archived").unwrap(), input)
        .await
        .unwrap_err();
    assert!(matches!(arch_err, CoachError::NotFound(_)));
    handle.abort();
}
