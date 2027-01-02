use super::*;
use axum::http::StatusCode;
use axum::response::IntoResponse as _;
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::net::TcpListener;

async fn spawn_router(app: Router) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), handle)
}

#[test]
fn test_fs_value_typed_accessors() {
    let s = FsValue::String("hi".into());
    let i = FsValue::Integer(7);
    let d = FsValue::Double(2.5);
    let b = FsValue::Boolean(true);
    let ts = FsValue::Timestamp(Utc::now());
    let arr = FsValue::Array(vec![s.clone()]);
    let map = FsValue::Map(BTreeMap::new());
    assert_eq!(s.as_str(), Some("hi"));
    assert_eq!(i.as_str(), None);
    assert_eq!(i.as_i64(), Some(7));
    assert_eq!(s.as_i64(), None);
    assert_eq!(d.as_f64(), Some(2.5));
    assert_eq!(s.as_f64(), None);
    assert_eq!(b.as_bool(), Some(true));
    assert_eq!(s.as_bool(), None);
    assert!(ts.as_timestamp().is_some());
    assert!(s.as_timestamp().is_none());
    assert_eq!(arr.as_array().map(<[FsValue]>::len), Some(1));
    assert!(s.as_array().is_none());
    assert!(map.as_map().is_some());
    assert!(s.as_map().is_none());
}

#[test]
fn test_fs_value_decode_errors_and_coercions() {
    assert!(FsValue::Double(f64::NAN).to_json().is_err());
    let bad_values = [
        json!("not-obj"),
        json!({ "unknown": 1 }),
        json!({ "stringValue": 1 }),
        json!({ "integerValue": "abc" }),
        json!({ "integerValue": true }),
        json!({ "doubleValue": "bad" }),
        json!({ "booleanValue": "yes" }),
        json!({ "timestampValue": 12 }),
        json!({ "timestampValue": "nope" }),
        json!({ "bytesValue": 12 }),
        json!({ "bytesValue": "!!!not-b64!!!" }),
    ];
    for bad in bad_values {
        assert!(
            FsValue::from_json(&bad).is_err(),
            "expected error for {bad}"
        );
    }
    assert_eq!(
        FsValue::from_json(&json!({ "integerValue": 99 })).unwrap(),
        FsValue::Integer(99)
    );
    assert_eq!(
        FsValue::from_json(&json!({ "mapValue": {} })).unwrap(),
        FsValue::Map(BTreeMap::new())
    );
    assert!(decode_document(&json!("bad")).is_err());
}

#[test]
fn test_encode_fields_enforces_size_limits_and_error_summary_formats() {
    let mut soft = BTreeMap::new();
    soft.insert(
        "blob".to_owned(),
        FsValue::String("a".repeat(DOC_SOFT_WARN_BYTES + 100)),
    );
    assert!(encode_fields(&soft).is_ok());

    let mut hard = BTreeMap::new();
    hard.insert(
        "blob".to_owned(),
        FsValue::String("a".repeat(DOC_HARD_MAX_BYTES + 100)),
    );
    assert!(encode_fields(&hard).is_err());

    assert_eq!(
        extract_firestore_error_summary(
            &json!({ "error": { "status": "ABORTED", "message": "conflict" } })
        )
        .as_deref(),
        Some("ABORTED: conflict")
    );
    assert_eq!(
        extract_firestore_error_summary(&json!({ "error": { "status": "NOT_FOUND" } })).as_deref(),
        Some("NOT_FOUND")
    );
    assert_eq!(
        extract_firestore_error_summary(&json!({ "error": { "message": "boom" } })).as_deref(),
        Some("boom")
    );
    assert_eq!(
        extract_firestore_error_summary(&json!([{ "error": { "status": "INTERNAL" } }])).as_deref(),
        Some("INTERNAL")
    );
    assert!(extract_firestore_error_summary(&json!({ "error": {} })).is_none());
    assert!(extract_firestore_error_summary(&json!({})).is_none());
}

#[tokio::test]
async fn test_metadata_token_provider_caches_and_handles_errors() {
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_ref = Arc::clone(&hits);
    let app = Router::new()
        .route(
            "/ok",
            get(move || {
                let count = hits_ref.fetch_add(1, Ordering::SeqCst);
                async move {
                    Json(json!({
                        "access_token": format!("tok-{count}"),
                        "expires_in": 3600
                    }))
                }
            }),
        )
        .route("/fail", get(|| async { StatusCode::INTERNAL_SERVER_ERROR }))
        .route("/bad", get(|| async { Json(json!({ "nope": true })) }));
    let (base, handle) = spawn_router(app).await;
    let http = Client::builder()
        .timeout(FIRESTORE_TIMEOUT)
        .build()
        .unwrap();

    let ok_provider = MetadataTokenProvider::new(http.clone(), format!("{base}/ok"));
    assert_eq!(ok_provider.bearer_token().await.unwrap(), "tok-0");
    assert_eq!(ok_provider.bearer_token().await.unwrap(), "tok-0");
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    let fail_provider = MetadataTokenProvider::new(http.clone(), format!("{base}/fail"));
    assert!(matches!(
        fail_provider.bearer_token().await,
        Err(FirestoreError::Auth(_))
    ));
    let bad_provider = MetadataTokenProvider::new(http, format!("{base}/bad"));
    assert!(matches!(
        bad_provider.bearer_token().await,
        Err(FirestoreError::Auth(_))
    ));

    let emu = EmulatorTokenProvider;
    assert_eq!(emu.bearer_token().await.unwrap(), "owner");
    assert!(FirestoreClient::from_config("my-proj", Some("127.0.0.1:8080/")).is_ok());
    assert!(FirestoreClient::from_config("my-proj", None).is_ok());
    handle.abort();
}

fn build_crud_router() -> Router {
    let docs_prefix = "/v1/projects/p/databases/(default)/documents";
    Router::new()
        .route(
            &format!("{docs_prefix}/users/{{uid}}"),
            patch(|Json(body): Json<Value>| async move {
                Json(json!({ "name": "projects/p/databases/(default)/documents/users/u1", "fields": body["fields"] }))
            })
            .merge(delete(|axum::extract::Path(uid): axum::extract::Path<String>| async move {
                match uid.as_str() {
                    "missing" => StatusCode::NOT_FOUND,
                    "err" => StatusCode::INTERNAL_SERVER_ERROR,
                    _ => StatusCode::OK,
                }
            }))
            .merge(get(|axum::extract::Path(uid): axum::extract::Path<String>| async move {
                if uid == "missing" {
                    return (StatusCode::NOT_FOUND, Json(json!({}))).into_response();
                }
                Json(json!({
                    "name": format!("projects/p/databases/(default)/documents/users/{uid}"),
                    "updateTime": "2026-12-31T08:00:00Z",
                    "fields": { "id": { "stringValue": uid } }
                }))
                .into_response()
            })),
        )
        .route(
            &format!("{docs_prefix}/system/config"),
            get(|| async { (StatusCode::NOT_FOUND, Json(json!({}))) }),
        )
        .route(
            &format!("{docs_prefix}/users"),
            get(|| async {
                Json(json!({
                    "documents": [{
                        "name": "projects/p/databases/(default)/documents/users/u1",
                        "fields": { "id": { "stringValue": "u1" } }
                    }],
                    "nextPageToken": "next-1"
                }))
            }),
        )
}

#[tokio::test]
async fn test_firestore_client_upsert_delete_list_meta_and_health() {
    let (host, handle) = spawn_router(build_crud_router()).await;
    let base = format!("{host}/v1/projects/p/databases/(default)/documents");
    let client =
        FirestoreClient::new_with_base_url("p", base, Arc::new(StaticTokenProvider("t".into())))
            .unwrap();

    let mut fields = BTreeMap::new();
    fields.insert("name".to_owned(), FsValue::String("Alice".into()));
    let upserted = client
        .upsert_document("users/u1", &fields, Some(&["name"]))
        .await
        .unwrap();
    assert_eq!(
        upserted.fields.get("name").and_then(FsValue::as_str),
        Some("Alice")
    );

    client.delete_document("users/u1").await.unwrap();
    client.delete_document("users/missing").await.unwrap();
    let del_err = client.delete_document("users/err").await.unwrap_err();
    assert!(matches!(
        del_err,
        FirestoreError::Http {
            status: Some(500),
            ..
        }
    ));

    let page = client
        .list_documents("users", 500, Some("tok"))
        .await
        .unwrap();
    assert_eq!(page.documents.len(), 1);
    assert_eq!(page.next_page_token.as_deref(), Some("next-1"));

    let meta = client
        .get_document_with_meta("users/u1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(meta.update_time.as_deref(), Some("2026-12-31T08:00:00Z"));
    assert!(
        client
            .get_document_with_meta("users/missing")
            .await
            .unwrap()
            .is_none()
    );
    client.health_check().await.unwrap();
    handle.abort();
}

fn build_query_tx_router() -> Router {
    let docs_prefix = "/v1/projects/p/databases/(default)/documents";
    Router::new()
        .route(
            &format!("{docs_prefix}:runQuery"),
            post(|| async {
                Json(json!([
                    { "readTime": "2026-12-31T08:00:00Z" },
                    { "document": { "name": "d1", "fields": { "k": { "stringValue": "v" } } } }
                ]))
            }),
        )
        .route(
            &format!("{docs_prefix}/users/u1:runQuery"),
            post(|| async {
                (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": { "status": "INVALID_ARGUMENT", "message": "bad" } })),
                )
            }),
        )
        .route(
            &format!("{docs_prefix}:batchGet"),
            post(|| async {
                Json(json!([{
                    "found": {
                        "name": "projects/p/databases/(default)/documents/users/u1",
                        "updateTime": "2026-12-31T08:00:00Z",
                        "fields": { "id": { "stringValue": "u1" } }
                    }
                }]))
            }),
        )
        .route(
            &format!("{docs_prefix}:commit"),
            post(|Json(body): Json<Value>| async move {
                assert!(body["writes"].is_array());
                Json(json!({ "writeResults": [] }))
            }),
        )
        .route(
            &format!("{docs_prefix}:beginTransaction"),
            post(|| async { Json(json!({})) }),
        )
        .route(
            &format!("{docs_prefix}:rollback"),
            post(|| async { Json(json!({})) }),
        )
}

#[tokio::test]
async fn test_firestore_client_query_commit_batch_get_and_tx_errors() {
    let docs_prefix = "/v1/projects/p/databases/(default)/documents";
    let (host, handle) = spawn_router(build_query_tx_router()).await;
    let base = format!("{host}{docs_prefix}");
    let client =
        FirestoreClient::new_with_base_url("p", base, Arc::new(StaticTokenProvider("t".into())))
            .unwrap();

    let docs = client.run_query(None, &json!({})).await.unwrap();
    assert_eq!(docs.len(), 1);
    let query_err = client
        .run_query(Some("users/u1"), &json!({}))
        .await
        .unwrap_err();
    assert!(matches!(
        query_err,
        FirestoreError::Http {
            status: Some(400),
            ..
        }
    ));

    assert!(
        client
            .batch_get_documents(&[], None)
            .await
            .unwrap()
            .is_empty()
    );
    let batch = client
        .batch_get_documents(&["users/u1".into(), "users/u2".into()], Some("tx-1"))
        .await
        .unwrap();
    assert!(batch[0].is_some());
    assert!(batch[1].is_none());

    let mut fields = BTreeMap::new();
    fields.insert("count".to_owned(), FsValue::Integer(1));
    client
        .commit_writes(&[
            CommitWrite {
                doc_path: "users/u1".into(),
                op: CommitOp::Upsert {
                    fields: fields.clone(),
                    update_mask: Some(vec!["count".into()]),
                },
            },
            CommitWrite {
                doc_path: "users/u2".into(),
                op: CommitOp::Delete,
            },
        ])
        .await
        .unwrap();
    client
        .commit_tx_writes(
            &[TxWrite {
                doc_path: "users/u3".into(),
                op: CommitOp::Delete,
                precondition: Some(DocumentPrecondition::Exists(true)),
                update_transforms: Vec::new(),
            }],
            Some("tx-1"),
        )
        .await
        .unwrap();
    client
        .increment_document_fields("users/u1", &fields, &["count"], &[("hits".into(), 2)])
        .await
        .unwrap();
    assert!(matches!(
        client.begin_transaction().await,
        Err(FirestoreError::Codec(_))
    ));
    client.rollback_transaction("tx-1").await.unwrap();
    handle.abort();
}

#[test]
fn test_resource_name_formats_full_document_path() {
    let client = FirestoreClient::new_with_base_url(
        "proj-1",
        "http://127.0.0.1:8080/v1/projects/proj-1/databases/(default)/documents",
        Arc::new(StaticTokenProvider("tok".into())),
    )
    .unwrap();
    assert_eq!(
        client.resource_name("users/u1/activities/act-42"),
        "projects/proj-1/databases/(default)/documents/users/u1/activities/act-42"
    );
}
