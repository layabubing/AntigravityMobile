use std::fs;

use antigravity_mobile_bridge::{
    antigravity::{
        extract_user_request_text, parse_transcript_files, AntigravityClient,
    },
    config::BridgeConfig,
    events::EventBus,
    quota::{
        load_encrypted_accounts, parse_models_quota_response, save_encrypted_accounts,
        QuotaManager, StoredAccount,
    },
    resign::{build_device_view, IosDeviceRecord, RegisterDeviceRequest, ResignManager},
    routes::{build_router, AppState},
};
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use chrono::{Duration, Utc};
use serde_json::{json, Value};
use tempfile::tempdir;
use tower::ServiceExt;

fn build_test_state() -> (tempfile::TempDir, AppState) {
    let dir = tempdir().expect("tempdir");
    let config = BridgeConfig::load_or_create_in(dir.path().to_path_buf()).expect("config");
    let events = EventBus::new(64);
    let antigravity = AntigravityClient::new(config.clone()).expect("antigravity client");
    let quota = QuotaManager::new(config.clone(), events.clone()).expect("quota manager");
    let resign = ResignManager::new(config.clone(), events.clone()).expect("resign manager");
    let state = AppState {
        config,
        antigravity,
        quota,
        resign,
        events,
    };
    (dir, state)
}

#[test]
fn encrypted_account_vault_roundtrip() {
    let dir = tempdir().expect("tempdir");
    let key_path = dir.path().join("master.key");
    let store_path = dir.path().join("accounts.enc.json");

    let accounts = vec![StoredAccount {
        id: "acc-1".into(),
        email: "dev1@example.com".into(),
        label: Some("Primary".into()),
        refresh_token: "1//0g_secret_refresh_token".into(),
        access_token: None,
        access_token_expires_at: None,
        oauth_client_id: Some("client-123".into()),
        oauth_client_secret: Some("secret-456".into()),
        project_id: Some("proj-abc".into()),
        tier: Some("PRO".into()),
        endpoint_override: None,
        created_at: Utc::now(),
    }];

    save_encrypted_accounts(&key_path, &store_path, &accounts).expect("save encrypted");

    let raw_file = fs::read_to_string(&store_path).expect("read raw file");
    assert!(
        !raw_file.contains("1//0g_secret_refresh_token"),
        "refresh token must never be stored in plaintext"
    );

    let loaded = load_encrypted_accounts(&key_path, &store_path).expect("load encrypted");
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].email, "dev1@example.com");
    assert_eq!(loaded[0].refresh_token, "1//0g_secret_refresh_token");
}

#[test]
fn quota_parser_extracts_model_fractions_and_statuses() {
    let payload = json!({
        "models": {
            "gemini-2.5-pro": {
                "displayName": "Gemini 2.5 Pro",
                "quotaInfo": {
                    "remainingFraction": 0.86,
                    "resetTime": "2026-12-14T18:00:00Z"
                }
            },
            "claude-sonnet-4-5": {
                "displayName": "Claude Sonnet 4.5",
                "quotaInfo": {
                    "remainingFraction": 0.15,
                    "resetTime": "2026-12-14T15:30:00Z"
                }
            },
            "gemini-2.5-flash": {
                "displayName": "Gemini 2.5 Flash",
                "quotaInfo": {
                    "remainingFraction": 0.0,
                    "resetTime": "2026-12-14T14:00:00Z"
                }
            }
        }
    });

    let parsed = parse_models_quota_response(&payload);
    assert_eq!(parsed.len(), 3);

    let claude = parsed.iter().find(|m| m.model_id == "claude-sonnet-4-5").unwrap();
    assert_eq!(claude.remaining_percent, 15);
    assert_eq!(claude.status, "warning");

    let flash = parsed.iter().find(|m| m.model_id == "gemini-2.5-flash").unwrap();
    assert_eq!(flash.remaining_percent, 0);
    assert_eq!(flash.status, "rate_limited");

    let pro = parsed.iter().find(|m| m.model_id == "gemini-2.5-pro").unwrap();
    assert_eq!(pro.remaining_percent, 86);
    assert_eq!(pro.status, "healthy");
}

#[test]
fn transcript_parser_extracts_user_request_and_resolves_truncated_lines() {
    assert_eq!(
        extract_user_request_text("<USER_REQUEST>\n检查状态\n</USER_REQUEST>\n<META/>"),
        "检查状态"
    );

    let dir = tempdir().expect("tempdir");
    let compact = dir.path().join("transcript.jsonl");
    let full = dir.path().join("transcript_full.jsonl");

    let line1 = json!({
        "step_index": 0,
        "source": "USER_EXPLICIT",
        "type": "USER_INPUT",
        "status": "DONE",
        "created_at": "2026-12-14T12:00:00Z",
        "content": "<USER_REQUEST>\n启动构建\n</USER_REQUEST>"
    });
    let line2_compact = json!({
        "step_index": 1,
        "source": "MODEL",
        "type": "PLANNER_RESPONSE",
        "status": "DONE",
        "created_at": "2026-12-14T12:00:05Z",
        "model": "gemini-4-neon-high",
        "content": "truncated...",
        "truncated_fields": ["content"]
    });
    let line2_full = json!({
        "step_index": 1,
        "source": "MODEL",
        "type": "PLANNER_RESPONSE",
        "status": "DONE",
        "created_at": "2026-12-14T12:00:05Z",
        "model": "gemini-4-neon-high",
        "content": "完整回复内容已恢复"
    });

    fs::write(&compact, format!("{line1}\n{line2_compact}\n")).unwrap();
    fs::write(&full, format!("{line1}\n{line2_full}\n")).unwrap();

    let messages = parse_transcript_files(&compact, &full, None, false).expect("parse");
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].role, "user");
    assert_eq!(messages[0].text.as_deref(), Some("启动构建"));
    assert_eq!(messages[1].role, "assistant");
    assert_eq!(messages[1].text.as_deref(), Some("完整回复内容已恢复"));
}

#[test]
fn ios_seven_day_lifecycle_state_transitions() {
    let now = Utc::now();
    let valid_dev = IosDeviceRecord {
        udid: "udid-valid".into(),
        name: "iPhone 16 Pro".into(),
        last_signed_at: now - Duration::days(2),
        expires_at: now + Duration::days(5),
        auto_resign_enabled: true,
        last_status: "registered".into(),
        last_error: None,
        history: Vec::new(),
    };
    let view_valid = build_device_view(&valid_dev, 48, now);
    assert_eq!(view_valid.lifecycle_state, "valid");
    assert!(!view_valid.needs_resign);

    let soon_dev = IosDeviceRecord {
        udid: "udid-soon".into(),
        name: "iPhone 16 Pro".into(),
        last_signed_at: now - Duration::days(6),
        expires_at: now + Duration::hours(24),
        auto_resign_enabled: true,
        last_status: "registered".into(),
        last_error: None,
        history: Vec::new(),
    };
    let view_soon = build_device_view(&soon_dev, 48, now);
    assert_eq!(view_soon.lifecycle_state, "expiring_soon");
    assert!(view_soon.needs_resign);

    let expired_dev = IosDeviceRecord {
        udid: "udid-expired".into(),
        name: "iPhone 16 Pro".into(),
        last_signed_at: now - Duration::days(8),
        expires_at: now - Duration::days(1),
        auto_resign_enabled: true,
        last_status: "registered".into(),
        last_error: None,
        history: Vec::new(),
    };
    let view_expired = build_device_view(&expired_dev, 48, now);
    assert_eq!(view_expired.lifecycle_state, "expired");
    assert_eq!(view_expired.remaining_seconds, 0);
    assert!(view_expired.needs_resign);
}

#[tokio::test]
async fn router_enforces_auth_serves_altsource_and_reads_live_antigravity() {
    let (_dir, state) = build_test_state();
    let token = state.config.auth_token.clone();
    let app = build_router(state.clone());

    let unauth_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth_resp.status(), StatusCode::UNAUTHORIZED);

    let altsource_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/ios/source.json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(altsource_resp.status(), StatusCode::OK);
    let altsource_bytes = axum::body::to_bytes(altsource_resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let altsource_json: Value = serde_json::from_slice(&altsource_bytes).unwrap();
    assert_eq!(
        altsource_json["apps"][0]["bundleIdentifier"],
        "com.layabubing.antigravitymobile"
    );

    let pair_resp = app
        .clone()
        .oneshot(Request::builder().uri("/pair").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(pair_resp.status(), StatusCode::OK);
    let pair_body = String::from_utf8(
        axum::body::to_bytes(pair_resp.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(pair_body.contains("<svg"));

    state
        .resign
        .register_device(RegisterDeviceRequest {
            udid: "00008120-0011223344556677".into(),
            name: "My iPhone".into(),
            last_signed_at: Some(Utc::now() - Duration::days(6)),
            auto_resign_enabled: Some(true),
        })
        .await
        .expect("register device");

    let refreshed_overview = state
        .resign
        .mark_device_refreshed("00008120-0011223344556677")
        .await
        .expect("mark refreshed");
    assert_eq!(refreshed_overview.devices.len(), 1);
    assert_eq!(refreshed_overview.devices[0].lifecycle_state, "valid");
    assert!(!refreshed_overview.devices[0].needs_resign);

    let health_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/health")
                .header("Authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(health_resp.status(), StatusCode::OK);
    let health_bytes = axum::body::to_bytes(health_resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let health_json: Value = serde_json::from_slice(&health_bytes).unwrap();
    assert_eq!(health_json["antigravity"]["connected"], true);

    let conv_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/conversations?pageSize=5")
                .header("Authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(conv_resp.status(), StatusCode::OK);
    let conv_bytes = axum::body::to_bytes(conv_resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let conv_json: Value = serde_json::from_slice(&conv_bytes).unwrap();
    let conversations = conv_json["conversations"].as_array().expect("conversations array");
    assert!(
        !conversations.is_empty(),
        "expected at least one real local Antigravity conversation"
    );

    let first_id = conversations[0]["id"].as_str().expect("conversation id");
    let transcript_resp = app
        .oneshot(
            Request::builder()
                .uri(format!("/api/conversations/{first_id}/transcript?limit=10"))
                .header("Authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(transcript_resp.status(), StatusCode::OK);
    let transcript_bytes = axum::body::to_bytes(transcript_resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let transcript_json: Value = serde_json::from_slice(&transcript_bytes).unwrap();
    assert_eq!(transcript_json["conversationId"], first_id);
}
