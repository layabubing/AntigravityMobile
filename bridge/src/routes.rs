use axum::{
    body::Body,
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::{header, StatusCode},
    middleware,
    response::{Html, IntoResponse, Response},
    routing::{delete, get, post},
    Json, Router,
};
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use qrcode::{render::svg, QrCode};
use serde::Deserialize;
use serde_json::{json, Value};
use tower_http::cors::{Any, CorsLayer};

use crate::{
    antigravity::{
        AntigravityClient, CreateConversationRequest, SendMessageRequest,
        UpdateConversationRequest,
    },
    auth::require_bearer_auth,
    config::BridgeConfig,
    error::{BridgeError, BridgeResult},
    events::{BridgeEvent, EventBus},
    quota::{ImportAccountRequest, QuotaManager, StartOAuthRequest},
    resign::{RegisterDeviceRequest, ResignManager, UpdateResignSettingsRequest},
};

#[derive(Clone)]
pub struct AppState {
    pub config: BridgeConfig,
    pub antigravity: AntigravityClient,
    pub quota: QuotaManager,
    pub resign: ResignManager,
    pub events: EventBus,
}

pub fn build_router(state: AppState) -> Router {
    let protected_api = Router::new()
        .route("/api/health", get(get_health))
        .route("/api/pairing", get(get_pairing_info))
        .route("/api/conversations", get(list_conversations).post(create_conversation))
        .route(
            "/api/conversations/{id}",
            get(get_conversation)
                .patch(update_conversation)
                .delete(delete_conversation),
        )
        .route("/api/conversations/{id}/transcript", get(get_transcript))
        .route("/api/conversations/{id}/messages", post(send_message))
        .route("/api/accounts", get(list_accounts))
        .route("/api/accounts/import", post(import_account))
        .route("/api/accounts/oauth/start", post(start_oauth))
        .route("/api/accounts/refresh", post(refresh_all_accounts))
        .route("/api/accounts/{id}", delete(remove_account))
        .route("/api/accounts/{id}/refresh", post(refresh_single_account))
        .route("/api/ios/resign", get(get_ios_resign_overview).patch(update_ios_resign_settings))
        .route("/api/ios/devices", post(register_ios_device))
        .route("/api/ios/devices/{udid}/resign", post(trigger_ios_resign))
        .route(
            "/api/ios/devices/{udid}/mark-refreshed",
            post(mark_ios_device_refreshed),
        )
        .route("/ws", get(ws_handler))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            require_bearer_auth,
        ));

    let public_routes = Router::new()
        .route("/ping", get(ping))
        .route("/pair", get(pair_html_page))
        .route("/oauth/callback", get(oauth_callback))
        .route("/ios/source.json", get(get_altsource_json))
        .route("/ios/AntigravityMobile.ipa", get(download_ipa));

    Router::new()
        .merge(public_routes)
        .merge(protected_api)
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        )
        .with_state(state)
}

async fn ping() -> Json<Value> {
    Json(json!({
        "service": "antigravity-mobile-bridge",
        "status": "ok",
        "serverTime": Utc::now().to_rfc3339(),
    }))
}

async fn get_health(State(state): State<AppState>) -> Json<Value> {
    let agy = state.antigravity.status().await;
    let accounts = state.quota.list_snapshots().await;
    let resign = state.resign.overview().await;
    Json(json!({
        "service": "antigravity-mobile-bridge",
        "version": env!("CARGO_PKG_VERSION"),
        "serverTime": Utc::now().to_rfc3339(),
        "antigravity": agy,
        "accountCount": accounts.len(),
        "iosDeviceCount": resign.devices.len(),
    }))
}

async fn get_pairing_info(State(state): State<AppState>) -> Json<Value> {
    Json(json!({
        "baseUrl": state.config.resolved_base_url(),
        "pairingUri": state.config.pairing_uri(),
        "token": state.config.auth_token,
    }))
}

async fn pair_html_page(State(state): State<AppState>) -> BridgeResult<Html<String>> {
    let uri = state.config.pairing_uri();
    let code = QrCode::new(uri.as_bytes())
        .map_err(|e| BridgeError::Internal(format!("QR generation failed: {e}")))?;
    let svg_markup = code
        .render::<svg::Color>()
        .min_dimensions(260, 260)
        .dark_color(svg::Color("#0F172A"))
        .light_color(svg::Color("#FFFFFF"))
        .build();

    let html = format!(
        r#"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8" />
<title>AntigravityMobile 扫码配对</title>
<style>
  body {{ font-family: system-ui, -apple-system, sans-serif; background: #0B1220; color: #F8FAFC; display: flex; justify-content: center; align-items: center; min-height: 100vh; margin: 0; }}
  .card {{ background: #111A2E; border: 1px solid #1E293B; border-radius: 20px; padding: 32px; max-width: 440px; text-align: center; box-shadow: 0 24px 60px rgba(0,0,0,0.45); }}
  .qr {{ background: #FFFFFF; padding: 16px; border-radius: 16px; display: inline-block; margin: 20px 0; }}
  code {{ display: block; background: #0B1220; padding: 10px 12px; border-radius: 10px; word-break: break-all; font-size: 12px; color: #93C5FD; margin-top: 12px; }}
</style>
</head>
<body>
  <div class="card">
    <h1>AntigravityMobile 配对</h1>
    <p>打开手机客户端设置页扫描下方二维码完成绑定</p>
    <div class="qr">{svg_markup}</div>
    <p>服务地址：{base}</p>
    <code>{uri}</code>
  </div>
</body>
</html>"#,
        base = state.config.resolved_base_url(),
        uri = uri,
    );
    Ok(Html(html))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListConversationsQuery {
    page_size: Option<u32>,
    include_archived: Option<bool>,
    page_token: Option<String>,
}

async fn list_conversations(
    State(state): State<AppState>,
    Query(query): Query<ListConversationsQuery>,
) -> BridgeResult<Json<Value>> {
    let res = state
        .antigravity
        .list_conversations(
            query.page_size.unwrap_or(50),
            query.include_archived.unwrap_or(false),
            query.page_token,
        )
        .await?;
    Ok(Json(serde_json::to_value(res)?))
}

async fn get_conversation(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> BridgeResult<Json<Value>> {
    let conv = state.antigravity.get_conversation(&id).await?;
    Ok(Json(serde_json::to_value(conv)?))
}

async fn create_conversation(
    State(state): State<AppState>,
    Json(req): Json<CreateConversationRequest>,
) -> BridgeResult<Json<Value>> {
    let conv = state.antigravity.create_conversation(req).await?;
    state.events.publish(BridgeEvent::ConversationsUpdated {
        updated_at: Utc::now(),
    });
    Ok(Json(serde_json::to_value(conv)?))
}

async fn update_conversation(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateConversationRequest>,
) -> BridgeResult<Json<Value>> {
    let conv = state.antigravity.update_conversation(&id, req).await?;
    state.events.publish(BridgeEvent::ConversationsUpdated {
        updated_at: Utc::now(),
    });
    Ok(Json(serde_json::to_value(conv)?))
}

async fn delete_conversation(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> BridgeResult<Json<Value>> {
    state.antigravity.delete_conversation(&id).await?;
    state.events.publish(BridgeEvent::ConversationsUpdated {
        updated_at: Utc::now(),
    });
    Ok(Json(json!({ "deleted": true, "id": id })))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TranscriptQuery {
    limit: Option<usize>,
    include_tool_outputs: Option<bool>,
}

async fn get_transcript(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<TranscriptQuery>,
) -> BridgeResult<Json<Value>> {
    let messages = state.antigravity.read_transcript(
        &id,
        query.limit,
        query.include_tool_outputs.unwrap_or(false),
    )?;
    Ok(Json(json!({
        "conversationId": id,
        "messages": messages,
    })))
}

async fn send_message(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<SendMessageRequest>,
) -> BridgeResult<Json<Value>> {
    let output = state
        .antigravity
        .send_message_to_conversation(&id, req)
        .await?;
    let now = Utc::now();
    state.events.publish(BridgeEvent::TranscriptUpdated {
        conversation_id: id.clone(),
        updated_at: now,
    });
    state
        .events
        .publish(BridgeEvent::ConversationsUpdated { updated_at: now });
    Ok(Json(json!({
        "sent": true,
        "conversationId": id,
        "output": output,
    })))
}

async fn list_accounts(State(state): State<AppState>) -> Json<Value> {
    let accounts = state.quota.list_snapshots().await;
    Json(json!({ "accounts": accounts }))
}

async fn import_account(
    State(state): State<AppState>,
    Json(req): Json<ImportAccountRequest>,
) -> BridgeResult<Json<Value>> {
    let snapshot = state.quota.import_account(req).await?;
    Ok(Json(serde_json::to_value(snapshot)?))
}

async fn start_oauth(
    State(state): State<AppState>,
    Json(req): Json<StartOAuthRequest>,
) -> BridgeResult<Json<Value>> {
    let resp = state.quota.start_oauth_flow(req).await?;
    Ok(Json(serde_json::to_value(resp)?))
}

#[derive(Debug, Deserialize)]
struct OAuthCallbackQuery {
    state: String,
    code: String,
}

async fn oauth_callback(
    State(state): State<AppState>,
    Query(query): Query<OAuthCallbackQuery>,
) -> BridgeResult<Html<String>> {
    let snap = state
        .quota
        .complete_oauth_callback(&query.state, &query.code)
        .await?;
    Ok(Html(format!(
        "<!doctype html><html><body style='font-family:sans-serif;padding:40px'><h2>账号绑定成功</h2><p>已添加 {} ({})，可以关闭此页面返回 AntigravityMobile。</p></body></html>",
        snap.email, snap.tier
    )))
}

async fn refresh_all_accounts(State(state): State<AppState>) -> Json<Value> {
    let accounts = state.quota.refresh_all_quotas().await;
    Json(json!({ "accounts": accounts }))
}

async fn refresh_single_account(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> BridgeResult<Json<Value>> {
    let snapshot = state.quota.refresh_single_account(&id).await?;
    Ok(Json(serde_json::to_value(snapshot)?))
}

async fn remove_account(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> BridgeResult<Json<Value>> {
    state.quota.remove_account(&id).await?;
    Ok(Json(json!({ "deleted": true, "id": id })))
}

async fn get_ios_resign_overview(State(state): State<AppState>) -> Json<Value> {
    let overview = state.resign.overview().await;
    Json(serde_json::to_value(overview).unwrap_or_else(|_| json!({})))
}

async fn update_ios_resign_settings(
    State(state): State<AppState>,
    Json(req): Json<UpdateResignSettingsRequest>,
) -> BridgeResult<Json<Value>> {
    let overview = state.resign.update_settings(req).await?;
    Ok(Json(serde_json::to_value(overview)?))
}

async fn register_ios_device(
    State(state): State<AppState>,
    Json(req): Json<RegisterDeviceRequest>,
) -> BridgeResult<Json<Value>> {
    let overview = state.resign.register_device(req).await?;
    Ok(Json(serde_json::to_value(overview)?))
}

async fn trigger_ios_resign(
    State(state): State<AppState>,
    Path(udid): Path<String>,
) -> BridgeResult<Json<Value>> {
    let overview = state.resign.trigger_resign(&udid).await?;
    Ok(Json(serde_json::to_value(overview)?))
}

async fn mark_ios_device_refreshed(
    State(state): State<AppState>,
    Path(udid): Path<String>,
) -> BridgeResult<Json<Value>> {
    let overview = state.resign.mark_device_refreshed(&udid).await?;
    Ok(Json(serde_json::to_value(overview)?))
}

async fn get_altsource_json(State(state): State<AppState>) -> Json<Value> {
    Json(state.resign.build_altsource_json().await)
}

async fn download_ipa(State(state): State<AppState>) -> BridgeResult<Response> {
    let path = state.resign.ipa_path().await;
    if !path.exists() {
        return Err(BridgeError::NotFound(format!(
            "IPA artifact not found at {}",
            path.display()
        )));
    }
    let bytes = tokio::fs::read(&path).await?;
    let resp = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"AntigravityMobile.ipa\"",
        )
        .body(Body::from(bytes))
        .map_err(|e| BridgeError::Internal(format!("failed to construct IPA response: {e}")))?;
    Ok(resp)
}

async fn ws_handler(ws: WebSocketUpgrade, State(state): State<AppState>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ws(socket, state))
}

async fn handle_ws(socket: WebSocket, state: AppState) {
    let (mut sender, mut receiver) = socket.split();
    let mut rx = state.events.subscribe();

    let initial_quota = BridgeEvent::QuotaUpdated {
        accounts: state.quota.list_snapshots().await,
        updated_at: Utc::now(),
    };
    if let Ok(txt) = serde_json::to_string(&initial_quota) {
        if sender.send(Message::Text(txt.into())).await.is_err() {
            return;
        }
    }

    let initial_resign = BridgeEvent::ResignStatusUpdated {
        overview: state.resign.overview().await,
        updated_at: Utc::now(),
    };
    if let Ok(txt) = serde_json::to_string(&initial_resign) {
        if sender.send(Message::Text(txt.into())).await.is_err() {
            return;
        }
    }

    let mut heartbeat = tokio::time::interval(std::time::Duration::from_secs(25));

    loop {
        tokio::select! {
            event = rx.recv() => {
                match event {
                    Ok(ev) => {
                        if let Ok(txt) = serde_json::to_string(&ev) {
                            if sender.send(Message::Text(txt.into())).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
            _ = heartbeat.tick() => {
                let hb = BridgeEvent::Heartbeat { server_time: Utc::now() };
                if let Ok(txt) = serde_json::to_string(&hb) {
                    if sender.send(Message::Text(txt.into())).await.is_err() {
                        break;
                    }
                }
            }
            incoming = receiver.next() => {
                match incoming {
                    Some(Ok(Message::Ping(data))) => {
                        if sender.send(Message::Pong(data)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}
