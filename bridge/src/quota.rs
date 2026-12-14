use std::{
    collections::HashMap,
    fs,
    path::Path,
    sync::Arc,
    time::Duration,
};

use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{DateTime, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::RwLock;
use tracing::{info, warn};
use uuid::Uuid;

use crate::{
    config::{ensure_parent_dir, BridgeConfig},
    error::{BridgeError, BridgeResult},
    events::{BridgeEvent, EventBus},
};

const DEFAULT_CLOUDCODE_BASE: &str = "https://cloudcode-pa.googleapis.com";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_USERINFO_URL: &str = "https://www.googleapis.com/oauth2/v2/userinfo";
const ANTIGRAVITY_USER_AGENT: &str = "antigravity/2.40.0 windows/amd64";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredAccount {
    pub id: String,
    pub email: String,
    pub label: Option<String>,
    pub refresh_token: String,
    pub access_token: Option<String>,
    pub access_token_expires_at: Option<DateTime<Utc>>,
    pub oauth_client_id: Option<String>,
    pub oauth_client_secret: Option<String>,
    pub project_id: Option<String>,
    pub tier: Option<String>,
    pub endpoint_override: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelQuotaInfo {
    pub model_id: String,
    pub display_name: String,
    pub remaining_fraction: f64,
    pub remaining_percent: u8,
    pub reset_time: Option<String>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountQuotaSnapshot {
    pub id: String,
    pub email: String,
    pub label: Option<String>,
    pub tier: String,
    pub project_id: Option<String>,
    pub status: String,
    pub min_remaining_percent: Option<u8>,
    pub models: Vec<ModelQuotaInfo>,
    pub last_checked_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportAccountRequest {
    pub email: Option<String>,
    pub label: Option<String>,
    pub refresh_token: String,
    pub oauth_client_id: Option<String>,
    pub oauth_client_secret: Option<String>,
    pub project_id: Option<String>,
    pub endpoint_override: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartOAuthRequest {
    pub label: Option<String>,
    pub oauth_client_id: Option<String>,
    pub oauth_client_secret: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartOAuthResponse {
    pub state: String,
    pub auth_url: String,
    pub redirect_uri: String,
}

#[derive(Debug, Clone)]
struct PendingOAuth {
    code_verifier: String,
    client_id: String,
    client_secret: Option<String>,
    redirect_uri: String,
    label: Option<String>,
    created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize)]
struct EncryptedVaultFile {
    version: u8,
    nonce_b64: String,
    ciphertext_b64: String,
}

#[derive(Clone)]
pub struct QuotaManager {
    config: BridgeConfig,
    http: reqwest::Client,
    events: EventBus,
    accounts: Arc<RwLock<Vec<StoredAccount>>>,
    snapshots: Arc<RwLock<HashMap<String, AccountQuotaSnapshot>>>,
    pending_oauth: Arc<RwLock<HashMap<String, PendingOAuth>>>,
}

impl QuotaManager {
    pub fn new(config: BridgeConfig, events: EventBus) -> BridgeResult<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()?;

        let loaded_accounts = load_encrypted_accounts(
            &config.master_key_path(),
            &config.accounts_store_path(),
        )?;

        let mut initial_snapshots = HashMap::new();
        for acc in &loaded_accounts {
            initial_snapshots.insert(acc.id.clone(), snapshot_placeholder(acc));
        }

        Ok(Self {
            config,
            http,
            events,
            accounts: Arc::new(RwLock::new(loaded_accounts)),
            snapshots: Arc::new(RwLock::new(initial_snapshots)),
            pending_oauth: Arc::new(RwLock::new(HashMap::new())),
        })
    }

    pub async fn list_snapshots(&self) -> Vec<AccountQuotaSnapshot> {
        let accounts = self.accounts.read().await;
        let snaps = self.snapshots.read().await;
        accounts
            .iter()
            .map(|acc| {
                snaps
                    .get(&acc.id)
                    .cloned()
                    .unwrap_or_else(|| snapshot_placeholder(acc))
            })
            .collect()
    }

    pub async fn import_account(
        &self,
        req: ImportAccountRequest,
    ) -> BridgeResult<AccountQuotaSnapshot> {
        if req.refresh_token.trim().is_empty() {
            return Err(BridgeError::BadRequest(
                "refreshToken cannot be empty".into(),
            ));
        }

        let id = Uuid::new_v4().to_string();
        let email = req
            .email
            .filter(|e| !e.trim().is_empty())
            .unwrap_or_else(|| format!("account-{}", &id[..8]));

        let account = StoredAccount {
            id: id.clone(),
            email,
            label: req.label.filter(|l| !l.trim().is_empty()),
            refresh_token: req.refresh_token.trim().to_string(),
            access_token: None,
            access_token_expires_at: None,
            oauth_client_id: req.oauth_client_id.filter(|v| !v.trim().is_empty()),
            oauth_client_secret: req.oauth_client_secret.filter(|v| !v.trim().is_empty()),
            project_id: req.project_id.filter(|v| !v.trim().is_empty()),
            tier: None,
            endpoint_override: req.endpoint_override.filter(|v| !v.trim().is_empty()),
            created_at: Utc::now(),
        };

        {
            let mut accounts = self.accounts.write().await;
            accounts.push(account.clone());
            save_encrypted_accounts(
                &self.config.master_key_path(),
                &self.config.accounts_store_path(),
                &accounts,
            )?;
        }

        let snap = self.refresh_single_account(&id).await?;
        self.publish_all_snapshots().await;
        Ok(snap)
    }

    pub async fn remove_account(&self, account_id: &str) -> BridgeResult<()> {
        let mut accounts = self.accounts.write().await;
        let before = accounts.len();
        accounts.retain(|a| a.id != account_id);
        if accounts.len() == before {
            return Err(BridgeError::NotFound(format!(
                "account not found: {account_id}"
            )));
        }
        save_encrypted_accounts(
            &self.config.master_key_path(),
            &self.config.accounts_store_path(),
            &accounts,
        )?;
        drop(accounts);

        self.snapshots.write().await.remove(account_id);
        self.publish_all_snapshots().await;
        Ok(())
    }

    pub async fn start_oauth_flow(
        &self,
        req: StartOAuthRequest,
    ) -> BridgeResult<StartOAuthResponse> {
        let client_id = req
            .oauth_client_id
            .filter(|v| !v.trim().is_empty())
            .or_else(|| self.config.oauth_client_id.clone())
            .ok_or_else(|| {
                BridgeError::BadRequest(
                    "oauthClientId is required (pass in request or set ANTIGRAVITY_OAUTH_CLIENT_ID)"
                        .into(),
                )
            })?;
        let client_secret = req
            .oauth_client_secret
            .filter(|v| !v.trim().is_empty())
            .or_else(|| self.config.oauth_client_secret.clone());

        let state = Uuid::new_v4().to_string();
        let mut verifier_bytes = [0u8; 32];
        rand::rng().fill_bytes(&mut verifier_bytes);
        let code_verifier = URL_SAFE_NO_PAD.encode(verifier_bytes);

        let challenge_hash = Sha256::digest(code_verifier.as_bytes());
        let code_challenge = URL_SAFE_NO_PAD.encode(challenge_hash);

        let redirect_uri = format!("http://127.0.0.1:{}/oauth/callback", self.config.port);

        let mut auth_url = url::Url::parse(GOOGLE_AUTH_URL)
            .map_err(|e| BridgeError::Internal(format!("invalid google auth url: {e}")))?;
        auth_url
            .query_pairs_mut()
            .append_pair("client_id", &client_id)
            .append_pair("redirect_uri", &redirect_uri)
            .append_pair("response_type", "code")
            .append_pair(
                "scope",
                "openid email profile https://www.googleapis.com/auth/cloud-platform",
            )
            .append_pair("access_type", "offline")
            .append_pair("prompt", "consent")
            .append_pair("code_challenge", &code_challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("state", &state);

        self.pending_oauth.write().await.insert(
            state.clone(),
            PendingOAuth {
                code_verifier,
                client_id,
                client_secret,
                redirect_uri: redirect_uri.clone(),
                label: req.label,
                created_at: Utc::now(),
            },
        );

        Ok(StartOAuthResponse {
            state,
            auth_url: auth_url.to_string(),
            redirect_uri,
        })
    }

    pub async fn complete_oauth_callback(
        &self,
        state: &str,
        code: &str,
    ) -> BridgeResult<AccountQuotaSnapshot> {
        let pending = self
            .pending_oauth
            .write()
            .await
            .remove(state)
            .ok_or_else(|| BridgeError::BadRequest("invalid or expired OAuth state".into()))?;

        if Utc::now()
            .signed_duration_since(pending.created_at)
            .num_minutes()
            > 15
        {
            return Err(BridgeError::BadRequest("OAuth state expired".into()));
        }

        let mut form = vec![
            ("grant_type", "authorization_code".to_string()),
            ("code", code.to_string()),
            ("redirect_uri", pending.redirect_uri.clone()),
            ("client_id", pending.client_id.clone()),
            ("code_verifier", pending.code_verifier.clone()),
        ];
        if let Some(secret) = &pending.client_secret {
            form.push(("client_secret", secret.clone()));
        }

        let token_resp = self.http.post(GOOGLE_TOKEN_URL).form(&form).send().await?;
        let token_status = token_resp.status();
        let token_body = token_resp.text().await?;
        if !token_status.is_success() {
            return Err(BridgeError::Upstream {
                status: token_status.as_u16(),
                message: format!("OAuth token exchange failed: {token_body}"),
            });
        }

        let token_json: Value = serde_json::from_str(&token_body)?;
        let access_token = token_json
            .get("access_token")
            .and_then(|v| v.as_str())
            .ok_or_else(|| BridgeError::Internal("OAuth response missing access_token".into()))?
            .to_string();
        let refresh_token = token_json
            .get("refresh_token")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                BridgeError::Internal(
                    "OAuth response missing refresh_token (revoke prior grant and re-authorize)"
                        .into(),
                )
            })?
            .to_string();
        let expires_in = token_json
            .get("expires_in")
            .and_then(|v| v.as_i64())
            .unwrap_or(3600);

        let userinfo_resp = self
            .http
            .get(GOOGLE_USERINFO_URL)
            .bearer_auth(&access_token)
            .send()
            .await?;
        let email = if userinfo_resp.status().is_success() {
            let info_json: Value = userinfo_resp.json().await?;
            info_json
                .get("email")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown@google.com")
                .to_string()
        } else {
            "unknown@google.com".to_string()
        };

        let id = Uuid::new_v4().to_string();
        let account = StoredAccount {
            id: id.clone(),
            email,
            label: pending.label,
            refresh_token,
            access_token: Some(access_token),
            access_token_expires_at: Some(Utc::now() + chrono::Duration::seconds(expires_in)),
            oauth_client_id: Some(pending.client_id),
            oauth_client_secret: pending.client_secret,
            project_id: None,
            tier: None,
            endpoint_override: None,
            created_at: Utc::now(),
        };

        {
            let mut accounts = self.accounts.write().await;
            accounts.push(account);
            save_encrypted_accounts(
                &self.config.master_key_path(),
                &self.config.accounts_store_path(),
                &accounts,
            )?;
        }

        let snap = self.refresh_single_account(&id).await?;
        self.publish_all_snapshots().await;
        Ok(snap)
    }

    pub async fn refresh_all_quotas(&self) -> Vec<AccountQuotaSnapshot> {
        let ids: Vec<String> = self
            .accounts
            .read()
            .await
            .iter()
            .map(|a| a.id.clone())
            .collect();

        for id in ids {
            if let Err(err) = self.refresh_single_account(&id).await {
                warn!(account_id = %id, error = %err, "failed to refresh account quota");
            }
        }
        self.publish_all_snapshots().await;
        self.list_snapshots().await
    }

    pub async fn refresh_single_account(
        &self,
        account_id: &str,
    ) -> BridgeResult<AccountQuotaSnapshot> {
        let mut account = {
            let accounts = self.accounts.read().await;
            accounts
                .iter()
                .find(|a| a.id == account_id)
                .cloned()
                .ok_or_else(|| BridgeError::NotFound(format!("account not found: {account_id}")))?
        };

        let result = self.fetch_account_quota_live(&mut account).await;

        let snapshot = match result {
            Ok(models) => {
                {
                    let mut accounts = self.accounts.write().await;
                    if let Some(slot) = accounts.iter_mut().find(|a| a.id == account_id) {
                        *slot = account.clone();
                    }
                    let _ = save_encrypted_accounts(
                        &self.config.master_key_path(),
                        &self.config.accounts_store_path(),
                        &accounts,
                    );
                }

                let min_pct = models.iter().map(|m| m.remaining_percent).min();
                let status = if models.iter().any(|m| m.status == "rate_limited") {
                    "rate_limited"
                } else if min_pct.is_some_and(|p| p <= 20) {
                    "warning"
                } else {
                    "healthy"
                }
                .to_string();

                AccountQuotaSnapshot {
                    id: account.id.clone(),
                    email: account.email.clone(),
                    label: account.label.clone(),
                    tier: account.tier.clone().unwrap_or_else(|| "UNKNOWN".into()),
                    project_id: account.project_id.clone(),
                    status,
                    min_remaining_percent: min_pct,
                    models,
                    last_checked_at: Some(Utc::now()),
                    last_error: None,
                }
            }
            Err(err) => AccountQuotaSnapshot {
                id: account.id.clone(),
                email: account.email.clone(),
                label: account.label.clone(),
                tier: account.tier.clone().unwrap_or_else(|| "UNKNOWN".into()),
                project_id: account.project_id.clone(),
                status: "error".into(),
                min_remaining_percent: None,
                models: Vec::new(),
                last_checked_at: Some(Utc::now()),
                last_error: Some(err.to_string()),
            },
        };

        self.snapshots
            .write()
            .await
            .insert(account_id.to_string(), snapshot.clone());
        Ok(snapshot)
    }

    async fn fetch_account_quota_live(
        &self,
        account: &mut StoredAccount,
    ) -> BridgeResult<Vec<ModelQuotaInfo>> {
        let access_token = self.ensure_fresh_access_token(account).await?;
        let base_url = account
            .endpoint_override
            .as_deref()
            .unwrap_or(DEFAULT_CLOUDCODE_BASE)
            .trim_end_matches('/');

        let load_url = format!("{base_url}/v1internal:loadCodeAssist");
        let load_resp = self
            .http
            .post(&load_url)
            .bearer_auth(&access_token)
            .header("User-Agent", ANTIGRAVITY_USER_AGENT)
            .json(&json!({
                "metadata": {
                    "ideType": "ANTIGRAVITY",
                    "platform": "WINDOWS",
                    "pluginType": "GEMINI"
                }
            }))
            .send()
            .await?;

        if load_resp.status().is_success() {
            if let Ok(load_json) = load_resp.json::<Value>().await {
                if let Some(proj) = extract_project_id(&load_json) {
                    account.project_id = Some(proj);
                }
                if let Some(tier) = extract_tier(&load_json) {
                    account.tier = Some(tier);
                }
            }
        }

        let models_url = format!("{base_url}/v1internal:fetchAvailableModels");
        let mut body = serde_json::Map::new();
        if let Some(project_id) = &account.project_id {
            body.insert("project".into(), Value::String(project_id.clone()));
        }

        let models_resp = self
            .http
            .post(&models_url)
            .bearer_auth(&access_token)
            .header("User-Agent", ANTIGRAVITY_USER_AGENT)
            .json(&Value::Object(body))
            .send()
            .await?;

        let status = models_resp.status();
        let text = models_resp.text().await?;
        if !status.is_success() {
            return Err(BridgeError::Upstream {
                status: status.as_u16(),
                message: format!("fetchAvailableModels failed: {text}"),
            });
        }

        let json_val: Value = serde_json::from_str(&text)?;
        Ok(parse_models_quota_response(&json_val))
    }

    async fn ensure_fresh_access_token(&self, account: &mut StoredAccount) -> BridgeResult<String> {
        if let (Some(token), Some(exp)) = (&account.access_token, account.access_token_expires_at) {
            if exp > Utc::now() + chrono::Duration::seconds(90) {
                return Ok(token.clone());
            }
        }

        let client_id = account
            .oauth_client_id
            .clone()
            .or_else(|| self.config.oauth_client_id.clone())
            .ok_or_else(|| {
                BridgeError::BadRequest(
                    "account missing oauthClientId for token refresh".into(),
                )
            })?;
        let client_secret = account
            .oauth_client_secret
            .clone()
            .or_else(|| self.config.oauth_client_secret.clone());

        let token_endpoint = if let Some(override_base) = &account.endpoint_override {
            if override_base.starts_with("http://127.0.0.1")
                || override_base.starts_with("http://localhost")
            {
                format!("{}/oauth/token", override_base.trim_end_matches('/'))
            } else {
                GOOGLE_TOKEN_URL.to_string()
            }
        } else {
            GOOGLE_TOKEN_URL.to_string()
        };

        let mut form = vec![
            ("grant_type", "refresh_token".to_string()),
            ("refresh_token", account.refresh_token.clone()),
            ("client_id", client_id),
        ];
        if let Some(secret) = client_secret {
            form.push(("client_secret", secret));
        }

        let resp = self.http.post(&token_endpoint).form(&form).send().await?;
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            return Err(BridgeError::Upstream {
                status: status.as_u16(),
                message: format!("OAuth refresh failed: {body}"),
            });
        }

        let json_val: Value = serde_json::from_str(&body)?;
        let access_token = json_val
            .get("access_token")
            .and_then(|v| v.as_str())
            .ok_or_else(|| BridgeError::Internal("token refresh response missing access_token".into()))?
            .to_string();
        let expires_in = json_val
            .get("expires_in")
            .and_then(|v| v.as_i64())
            .unwrap_or(3600);

        account.access_token = Some(access_token.clone());
        account.access_token_expires_at = Some(Utc::now() + chrono::Duration::seconds(expires_in));
        Ok(access_token)
    }

    async fn publish_all_snapshots(&self) {
        let accounts = self.list_snapshots().await;
        self.events.publish(BridgeEvent::QuotaUpdated {
            accounts,
            updated_at: Utc::now(),
        });
    }

    pub fn spawn_background_poller(self) {
        let interval = Duration::from_secs(self.config.quota_poll_interval_secs.max(15));
        tokio::spawn(async move {
            info!(interval_secs = interval.as_secs(), "multi-account quota poller started");
            loop {
                self.refresh_all_quotas().await;
                tokio::time::sleep(interval).await;
            }
        });
    }
}

fn snapshot_placeholder(acc: &StoredAccount) -> AccountQuotaSnapshot {
    AccountQuotaSnapshot {
        id: acc.id.clone(),
        email: acc.email.clone(),
        label: acc.label.clone(),
        tier: acc.tier.clone().unwrap_or_else(|| "UNKNOWN".into()),
        project_id: acc.project_id.clone(),
        status: "pending".into(),
        min_remaining_percent: None,
        models: Vec::new(),
        last_checked_at: None,
        last_error: None,
    }
}

fn extract_project_id(val: &Value) -> Option<String> {
    if let Some(s) = val.get("cloudaicompanionProject").and_then(|v| v.as_str()) {
        if !s.trim().is_empty() {
            return Some(s.to_string());
        }
    }
    if let Some(s) = val
        .get("cloudaicompanionProject")
        .and_then(|v| v.get("id"))
        .and_then(|v| v.as_str())
    {
        if !s.trim().is_empty() {
            return Some(s.to_string());
        }
    }
    None
}

fn extract_tier(val: &Value) -> Option<String> {
    for key in ["paidTier", "currentTier"] {
        if let Some(id) = val
            .get(key)
            .and_then(|v| v.get("id"))
            .and_then(|v| v.as_str())
        {
            if !id.trim().is_empty() {
                return Some(id.to_string());
            }
        }
    }
    None
}

pub fn parse_models_quota_response(val: &Value) -> Vec<ModelQuotaInfo> {
    let mut results = Vec::new();

    if let Some(models_obj) = val.get("models").and_then(|v| v.as_object()) {
        for (model_id, entry) in models_obj {
            if let Some(info) = parse_single_model_entry(model_id, entry) {
                results.push(info);
            }
        }
    } else if let Some(models_arr) = val.get("models").and_then(|v| v.as_array()) {
        for entry in models_arr {
            let model_id = entry
                .get("id")
                .or_else(|| entry.get("model"))
                .and_then(|v| v.as_str())
                .unwrap_or("unknown");
            if let Some(info) = parse_single_model_entry(model_id, entry) {
                results.push(info);
            }
        }
    }

    results.sort_by(|a, b| a.model_id.cmp(&b.model_id));
    results
}

fn parse_single_model_entry(model_id: &str, entry: &Value) -> Option<ModelQuotaInfo> {
    let quota_info = entry.get("quotaInfo")?;
    let remaining_fraction = quota_info
        .get("remainingFraction")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0)
        .clamp(0.0, 1.0);
    let remaining_percent = (remaining_fraction * 100.0).round() as u8;
    let reset_time = quota_info
        .get("resetTime")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let display_name = entry
        .get("displayName")
        .and_then(|v| v.as_str())
        .unwrap_or(model_id)
        .to_string();

    let status = if remaining_percent == 0 {
        "rate_limited"
    } else if remaining_percent <= 20 {
        "warning"
    } else {
        "healthy"
    }
    .to_string();

    Some(ModelQuotaInfo {
        model_id: model_id.to_string(),
        display_name,
        remaining_fraction,
        remaining_percent,
        reset_time,
        status,
    })
}

fn load_or_create_master_key(key_path: &Path) -> BridgeResult<[u8; 32]> {
    if key_path.exists() {
        let encoded = fs::read_to_string(key_path)?;
        let decoded = URL_SAFE_NO_PAD
            .decode(encoded.trim())
            .map_err(|e| BridgeError::Internal(format!("corrupted master key: {e}")))?;
        if decoded.len() != 32 {
            return Err(BridgeError::Internal(
                "invalid master key length (expected 32 bytes)".into(),
            ));
        }
        let mut key = [0u8; 32];
        key.copy_from_slice(&decoded);
        return Ok(key);
    }

    ensure_parent_dir(key_path)?;
    let mut key = [0u8; 32];
    rand::rng().fill_bytes(&mut key);
    fs::write(key_path, URL_SAFE_NO_PAD.encode(key))?;
    Ok(key)
}

pub fn save_encrypted_accounts(
    key_path: &Path,
    store_path: &Path,
    accounts: &[StoredAccount],
) -> BridgeResult<()> {
    let key = load_or_create_master_key(key_path)?;
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|e| BridgeError::Internal(format!("aes init failed: {e}")))?;

    let mut nonce_bytes = [0u8; 12];
    rand::rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let plaintext = serde_json::to_vec(accounts)?;
    let ciphertext = cipher
        .encrypt(nonce, plaintext.as_ref())
        .map_err(|e| BridgeError::Internal(format!("encrypt accounts failed: {e}")))?;

    let envelope = EncryptedVaultFile {
        version: 1,
        nonce_b64: URL_SAFE_NO_PAD.encode(nonce_bytes),
        ciphertext_b64: URL_SAFE_NO_PAD.encode(ciphertext),
    };

    ensure_parent_dir(store_path)?;
    fs::write(store_path, serde_json::to_string_pretty(&envelope)?)?;
    Ok(())
}

pub fn load_encrypted_accounts(
    key_path: &Path,
    store_path: &Path,
) -> BridgeResult<Vec<StoredAccount>> {
    if !store_path.exists() {
        return Ok(Vec::new());
    }
    let key = load_or_create_master_key(key_path)?;
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|e| BridgeError::Internal(format!("aes init failed: {e}")))?;

    let raw = fs::read_to_string(store_path)?;
    let envelope: EncryptedVaultFile = serde_json::from_str(&raw)?;
    let nonce_bytes = URL_SAFE_NO_PAD
        .decode(envelope.nonce_b64.trim())
        .map_err(|e| BridgeError::Internal(format!("invalid vault nonce: {e}")))?;
    let ciphertext = URL_SAFE_NO_PAD
        .decode(envelope.ciphertext_b64.trim())
        .map_err(|e| BridgeError::Internal(format!("invalid vault ciphertext: {e}")))?;

    let plaintext = cipher
        .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext.as_ref())
        .map_err(|e| BridgeError::Internal(format!("decrypt accounts failed: {e}")))?;

    Ok(serde_json::from_slice(&plaintext)?)
}
