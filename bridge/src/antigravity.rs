use std::{
    fs::{self, File},
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use chrono::Utc;
use notify::{EventKind, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::process::Command;
use tracing::{debug, info, warn};

use crate::{
    config::BridgeConfig,
    error::{BridgeError, BridgeResult},
    events::{BridgeEvent, EventBus},
};

#[derive(Debug, Clone)]
pub struct AntigravityEndpoint {
    pub address: String,
    pub csrf_token: String,
    pub ls_version: Option<String>,
    pub source: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HubDiscoveryFile {
    pid: Option<u32>,
    http_port: Option<u16>,
    https_port: Option<u16>,
    ls_version: Option<String>,
    csrf_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationMetadata {
    pub create_time: Option<String>,
    pub project_id: Option<String>,
    pub environment_id: Option<String>,
    pub parent_conversation_id: Option<String>,
    pub root_conversation_id: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationAnnotations {
    pub title: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub archived: Option<bool>,
    pub pinned: Option<bool>,
    pub starred: Option<bool>,
    pub conversation_group_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationState {
    pub summary: Option<String>,
    pub run_state: Option<String>,
    pub update_time: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub id: String,
    pub metadata: Option<ConversationMetadata>,
    #[serde(default)]
    pub annotations: ConversationAnnotations,
    #[serde(default)]
    pub state: ConversationState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListConversationsResponse {
    #[serde(default)]
    pub conversations: Vec<Conversation>,
    pub next_page_token: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateConversationRequest {
    pub title: Option<String>,
    pub model: Option<String>,
    pub project_id: Option<String>,
    pub prompt: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendMessageRequest {
    pub content: String,
    pub model: Option<String>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateConversationRequest {
    pub title: Option<String>,
    pub archived: Option<bool>,
    pub pinned: Option<bool>,
    pub starred: Option<bool>,
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptToolCall {
    pub name: String,
    pub args: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptMessage {
    pub step_index: u64,
    pub role: String,
    pub entry_type: String,
    pub status: String,
    pub created_at: Option<String>,
    pub text: Option<String>,
    pub thinking: Option<String>,
    pub model: Option<String>,
    pub tool_calls: Vec<TranscriptToolCall>,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AntigravityStatus {
    pub connected: bool,
    pub address: Option<String>,
    pub ls_version: Option<String>,
    pub discovery_source: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct AntigravityClient {
    config: BridgeConfig,
    http: reqwest::Client,
}

impl AntigravityClient {
    pub fn new(config: BridgeConfig) -> BridgeResult<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()?;
        Ok(Self { config, http })
    }

    pub async fn status(&self) -> AntigravityStatus {
        match self.discover_endpoint().await {
            Ok(ep) => AntigravityStatus {
                connected: true,
                address: Some(ep.address),
                ls_version: ep.ls_version,
                discovery_source: Some(ep.source),
                error: None,
            },
            Err(err) => AntigravityStatus {
                connected: false,
                address: None,
                ls_version: None,
                discovery_source: None,
                error: Some(err.to_string()),
            },
        }
    }

    pub async fn discover_endpoint(&self) -> BridgeResult<AntigravityEndpoint> {
        if let (Ok(addr), Ok(token)) = (
            std::env::var("ANTIGRAVITY_LS_ADDRESS"),
            std::env::var("ANTIGRAVITY_CSRF_TOKEN"),
        ) {
            if !addr.trim().is_empty() && !token.trim().is_empty() {
                let candidate = AntigravityEndpoint {
                    address: addr.trim().to_string(),
                    csrf_token: token.trim().to_string(),
                    ls_version: std::env::var("ANTIGRAVITY_LS_VERSION").ok(),
                    source: "environment".to_string(),
                };
                if self.probe_endpoint(&candidate).await {
                    return Ok(candidate);
                }
            }
        }

        let daemon_dir = self.config.antigravity_daemon_dir();
        if !daemon_dir.exists() {
            return Err(BridgeError::AntigravityUnavailable(format!(
                "daemon directory not found: {}",
                daemon_dir.display()
            )));
        }

        let mut entries: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
        for item in fs::read_dir(&daemon_dir)? {
            let entry = item?;
            let path = entry.path();
            let file_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            if file_name.starts_with("hub_") && file_name.ends_with(".json") {
                let modified = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                entries.push((modified, path));
            }
        }

        entries.sort_by(|a, b| b.0.cmp(&a.0));

        for (_, path) in entries {
            let Ok(raw) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(hub) = serde_json::from_str::<HubDiscoveryFile>(&raw) else {
                continue;
            };
            let Some(http_port) = hub.http_port else {
                continue;
            };
            let candidate = AntigravityEndpoint {
                address: format!("127.0.0.1:{http_port}"),
                csrf_token: hub.csrf_token,
                ls_version: hub.ls_version,
                source: path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("hub.json")
                    .to_string(),
            };
            if self.probe_endpoint(&candidate).await {
                debug!(
                    address = %candidate.address,
                    pid = ?hub.pid,
                    https_port = ?hub.https_port,
                    "discovered active Antigravity language server"
                );
                return Ok(candidate);
            }
        }

        Err(BridgeError::AntigravityUnavailable(
            "no active Antigravity desktop language server instance responded".into(),
        ))
    }

    async fn probe_endpoint(&self, ep: &AntigravityEndpoint) -> bool {
        let url = format!(
            "http://{}/product.v1.ConversationService/ListConversations",
            ep.address
        );
        let resp = self
            .http
            .post(&url)
            .timeout(Duration::from_secs(2))
            .header("Content-Type", "application/json")
            .header("Connect-Protocol-Version", "1")
            .header("x-antigravity-csrf-token", &ep.csrf_token)
            .json(&json!({ "pageSize": 1, "includeArchived": false }))
            .send()
            .await;

        matches!(resp, Ok(r) if r.status().is_success())
    }

    async fn call_conversation_service(
        &self,
        method: &str,
        body: Value,
    ) -> BridgeResult<Value> {
        let ep = self.discover_endpoint().await?;
        let url = format!(
            "http://{}/product.v1.ConversationService/{}",
            ep.address, method
        );

        let resp = self
            .http
            .post(&url)
            .header("Content-Type", "application/json")
            .header("Connect-Protocol-Version", "1")
            .header("x-antigravity-csrf-token", &ep.csrf_token)
            .json(&body)
            .send()
            .await?;

        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            return Err(BridgeError::Upstream {
                status: status.as_u16(),
                message: format!("ConversationService/{method} failed: {text}"),
            });
        }

        if text.trim().is_empty() {
            return Ok(json!({}));
        }
        Ok(serde_json::from_str(&text)?)
    }

    pub async fn list_conversations(
        &self,
        page_size: u32,
        include_archived: bool,
        page_token: Option<String>,
    ) -> BridgeResult<ListConversationsResponse> {
        let mut payload = json!({
            "pageSize": page_size.clamp(1, 100),
            "includeArchived": include_archived,
        });
        if let Some(token) = page_token.filter(|t| !t.trim().is_empty()) {
            payload["pageToken"] = Value::String(token);
        }
        let value = self
            .call_conversation_service("ListConversations", payload)
            .await?;
        Ok(serde_json::from_value(value)?)
    }

    pub async fn get_conversation(&self, conversation_id: &str) -> BridgeResult<Conversation> {
        validate_conversation_id(conversation_id)?;
        let value = self
            .call_conversation_service(
                "GetConversation",
                json!({ "conversationId": conversation_id }),
            )
            .await?;
        Ok(serde_json::from_value(value)?)
    }

    pub async fn create_conversation(
        &self,
        req: CreateConversationRequest,
    ) -> BridgeResult<Conversation> {
        let mut payload = serde_json::Map::new();
        if let Some(title) = req.title.filter(|t| !t.trim().is_empty()) {
            payload.insert("title".into(), Value::String(title));
        }
        if let Some(model) = req.model.filter(|m| !m.trim().is_empty()) {
            payload.insert("model".into(), Value::String(model));
        }
        if let Some(project_id) = req.project_id.filter(|p| !p.trim().is_empty()) {
            payload.insert("projectId".into(), Value::String(project_id));
        }
        if !req.tags.is_empty() {
            payload.insert("tags".into(), serde_json::to_value(req.tags)?);
        }
        if let Some(prompt) = req.prompt.filter(|p| !p.trim().is_empty()) {
            payload.insert("prompt".into(), json!([{ "text": prompt }]));
        }

        let value = self
            .call_conversation_service("CreateConversation", Value::Object(payload))
            .await?;
        let conv_val = value.get("conversation").cloned().unwrap_or(value);
        Ok(serde_json::from_value(conv_val)?)
    }

    pub async fn update_conversation(
        &self,
        conversation_id: &str,
        req: UpdateConversationRequest,
    ) -> BridgeResult<Conversation> {
        validate_conversation_id(conversation_id)?;
        let mut annotations = serde_json::Map::new();
        if let Some(title) = req.title {
            annotations.insert("title".into(), Value::String(title));
        }
        if let Some(archived) = req.archived {
            annotations.insert("archived".into(), Value::Bool(archived));
        }
        if let Some(pinned) = req.pinned {
            annotations.insert("pinned".into(), Value::Bool(pinned));
        }
        if let Some(starred) = req.starred {
            annotations.insert("starred".into(), Value::Bool(starred));
        }
        if let Some(tags) = req.tags {
            annotations.insert("tags".into(), serde_json::to_value(tags)?);
        }

        let value = self
            .call_conversation_service(
                "UpdateConversation",
                json!({
                    "conversationId": conversation_id,
                    "annotations": Value::Object(annotations),
                }),
            )
            .await?;
        Ok(serde_json::from_value(value)?)
    }

    pub async fn delete_conversation(&self, conversation_id: &str) -> BridgeResult<()> {
        validate_conversation_id(conversation_id)?;
        self.call_conversation_service(
            "DeleteConversation",
            json!({ "conversationId": conversation_id }),
        )
        .await?;
        Ok(())
    }

    pub async fn send_message_to_conversation(
        &self,
        conversation_id: &str,
        req: SendMessageRequest,
    ) -> BridgeResult<String> {
        validate_conversation_id(conversation_id)?;
        if req.content.trim().is_empty() {
            return Err(BridgeError::BadRequest(
                "message content cannot be empty".into(),
            ));
        }

        let ep = self.discover_endpoint().await?;
        let mut args: Vec<String> = vec!["send-message".into(), "--as-user".into()];
        if let Some(model) = req.model.filter(|m| !m.trim().is_empty()) {
            args.push(format!("--model={model}"));
        }
        if let Some(title) = req.title.filter(|t| !t.trim().is_empty()) {
            args.push(format!("--title={title}"));
        }
        args.push(conversation_id.to_string());
        args.push(req.content);

        let output = self.run_agentapi(&ep, &args).await?;
        Ok(output)
    }

    async fn run_agentapi(
        &self,
        ep: &AntigravityEndpoint,
        args: &[String],
    ) -> BridgeResult<String> {
        let mut cmd = if let Ok(exe) = std::env::var("ANTIGRAVITY_AGENTAPI_EXE") {
            let mut c = Command::new(exe);
            c.arg("agentapi");
            c
        } else {
            let bin_dir = self.config.antigravity_bin_dir();
            if cfg!(windows) {
                let bat = bin_dir.join("agentapi.bat");
                if !bat.exists() {
                    return Err(BridgeError::AntigravityUnavailable(format!(
                        "agentapi.bat not found at {}",
                        bat.display()
                    )));
                }
                let mut c = Command::new("cmd");
                c.arg("/C").arg(bat);
                c
            } else {
                let bin = bin_dir.join("agentapi");
                if !bin.exists() {
                    return Err(BridgeError::AntigravityUnavailable(format!(
                        "agentapi binary not found at {}",
                        bin.display()
                    )));
                }
                Command::new(bin)
            }
        };

        cmd.args(args)
            .env("ANTIGRAVITY_LS_ADDRESS", &ep.address)
            .env("ANTIGRAVITY_CSRF_TOKEN", &ep.csrf_token)
            .env(
                "ANTIGRAVITY_APP_DATA_DIR",
                self.config.antigravity_app_data_dir.to_string_lossy().as_ref(),
            )
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let out = cmd.output().await?;
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();

        if !out.status.success() {
            return Err(BridgeError::Internal(format!(
                "agentapi exited with {:?}: stderr={stderr}, stdout={stdout}",
                out.status.code()
            )));
        }

        Ok(if stdout.is_empty() { stderr } else { stdout })
    }

    pub fn read_transcript(
        &self,
        conversation_id: &str,
        limit: Option<usize>,
        include_tool_outputs: bool,
    ) -> BridgeResult<Vec<TranscriptMessage>> {
        validate_conversation_id(conversation_id)?;
        let logs_dir = self
            .config
            .antigravity_brain_dir()
            .join(conversation_id)
            .join(".system_generated")
            .join("logs");

        let compact_path = logs_dir.join("transcript.jsonl");
        let full_path = logs_dir.join("transcript_full.jsonl");

        if !compact_path.exists() {
            return Ok(Vec::new());
        }

        parse_transcript_files(&compact_path, &full_path, limit, include_tool_outputs)
    }
}

pub fn validate_conversation_id(conversation_id: &str) -> BridgeResult<()> {
    if conversation_id.is_empty()
        || !conversation_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(BridgeError::BadRequest(format!(
            "invalid conversation_id: {conversation_id}"
        )));
    }
    Ok(())
}

pub fn parse_transcript_files(
    compact_path: &Path,
    full_path: &Path,
    limit: Option<usize>,
    include_tool_outputs: bool,
) -> BridgeResult<Vec<TranscriptMessage>> {
    let compact_lines = read_nonempty_lines(compact_path)?;
    let full_lines = if full_path.exists() {
        Some(read_nonempty_lines(full_path)?)
    } else {
        None
    };

    let mut messages = Vec::new();
    for (idx, line) in compact_lines.iter().enumerate() {
        let mut parsed: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => continue,
        };

        let is_truncated = parsed
            .get("truncated_fields")
            .and_then(|v| v.as_array())
            .is_some_and(|arr| !arr.is_empty());

        if is_truncated {
            if let Some(full) = &full_lines {
                if let Some(full_line) = full.get(idx) {
                    if let Ok(full_val) = serde_json::from_str::<Value>(full_line) {
                        parsed = full_val;
                    }
                }
            }
        }

        let entry_type = parsed
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("UNKNOWN")
            .to_string();

        if !include_tool_outputs && entry_type == "GENERIC" {
            continue;
        }

        let source = parsed
            .get("source")
            .and_then(|v| v.as_str())
            .unwrap_or("UNKNOWN");

        let role = match (source, entry_type.as_str()) {
            ("USER_EXPLICIT", _) | (_, "USER_INPUT") => "user",
            ("MODEL", "PLANNER_RESPONSE") => "assistant",
            ("MODEL", "GENERIC") => "tool",
            ("SYSTEM", _) => "system",
            _ => "other",
        }
        .to_string();

        let raw_content = parsed
            .get("content")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let text = match (role.as_str(), raw_content) {
            ("user", Some(content)) => Some(extract_user_request_text(&content)),
            (_, other) => other,
        };

        let thinking = parsed
            .get("thinking")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let tool_calls = parsed
            .get("tool_calls")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|tc| {
                        let name = tc.get("name")?.as_str()?.to_string();
                        let args = tc.get("args").cloned().unwrap_or(Value::Null);
                        Some(TranscriptToolCall { name, args })
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        if role == "assistant" && text.is_none() && tool_calls.is_empty() && thinking.is_none() {
            continue;
        }

        messages.push(TranscriptMessage {
            step_index: parsed
                .get("step_index")
                .and_then(|v| v.as_u64())
                .unwrap_or(idx as u64),
            role,
            entry_type,
            status: parsed
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("DONE")
                .to_string(),
            created_at: parsed
                .get("created_at")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            text,
            thinking,
            model: parsed
                .get("model")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            tool_calls,
            input_tokens: parsed.get("input_tokens").and_then(|v| v.as_u64()),
            output_tokens: parsed.get("output_tokens").and_then(|v| v.as_u64()),
        });
    }

    if let Some(max_items) = limit {
        if messages.len() > max_items {
            messages = messages.split_off(messages.len() - max_items);
        }
    }

    Ok(messages)
}

fn read_nonempty_lines(path: &Path) -> BridgeResult<Vec<String>> {
    let file = File::open(path)?;
    let reader = BufReader::new(file);
    let mut out = Vec::new();
    for line in reader.lines() {
        let l = line?;
        if !l.trim().is_empty() {
            out.push(l);
        }
    }
    Ok(out)
}

pub fn extract_user_request_text(raw: &str) -> String {
    const START_TAG: &str = "<USER_REQUEST>";
    const END_TAG: &str = "</USER_REQUEST>";
    if let Some(start) = raw.find(START_TAG) {
        let after_start = &raw[start + START_TAG.len()..];
        if let Some(end) = after_start.find(END_TAG) {
            return after_start[..end].trim().to_string();
        }
    }
    raw.trim().to_string()
}

pub fn spawn_transcript_watcher(brain_dir: PathBuf, events: EventBus) {
    if !brain_dir.exists() {
        warn!(
            path = %brain_dir.display(),
            "Antigravity brain directory does not exist; transcript watcher skipped"
        );
        return;
    }

    std::thread::spawn(move || {
        let watch_root = brain_dir.clone();
        let bus = events.clone();
        let watcher_res = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            let Ok(event) = res else {
                return;
            };
            if !matches!(event.kind, EventKind::Modify(_) | EventKind::Create(_)) {
                return;
            }
            for path in event.paths {
                let is_transcript = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| name == "transcript.jsonl");
                if !is_transcript {
                    continue;
                }
                if let Ok(rel) = path.strip_prefix(&watch_root) {
                    if let Some(conv_id) = rel.iter().next().and_then(|s| s.to_str()) {
                        let now = Utc::now();
                        bus.publish(BridgeEvent::TranscriptUpdated {
                            conversation_id: conv_id.to_string(),
                            updated_at: now,
                        });
                        bus.publish(BridgeEvent::ConversationsUpdated { updated_at: now });
                    }
                }
            }
        });

        let mut watcher = match watcher_res {
            Ok(w) => w,
            Err(err) => {
                warn!(error = %err, "failed to create transcript filesystem watcher");
                return;
            }
        };

        if let Err(err) = watcher.watch(&brain_dir, RecursiveMode::Recursive) {
            warn!(error = %err, "failed to watch Antigravity brain directory");
            return;
        }

        info!(path = %brain_dir.display(), "transcript watcher started");
        loop {
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}
