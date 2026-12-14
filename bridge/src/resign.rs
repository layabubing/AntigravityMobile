use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::{process::Command, sync::RwLock};
use tracing::{info, warn};

use crate::{
    config::{ensure_parent_dir, BridgeConfig},
    error::{BridgeError, BridgeResult},
    events::{BridgeEvent, EventBus},
};

const SEVEN_DAYS_HOURS: i64 = 7 * 24;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResignLogEntry {
    pub timestamp: DateTime<Utc>,
    pub backend: String,
    pub success: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IosDeviceRecord {
    pub udid: String,
    pub name: String,
    pub last_signed_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub auto_resign_enabled: bool,
    pub last_status: String,
    pub last_error: Option<String>,
    #[serde(default)]
    pub history: Vec<ResignLogEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResignConfigState {
    pub app_name: String,
    pub bundle_identifier: String,
    pub app_version: String,
    pub min_os_version: String,
    pub ipa_path: String,
    pub resign_backend: String,
    pub sideloader_cli_path: Option<String>,
    pub resign_script_path: Option<String>,
    pub apple_id: Option<String>,
    pub resign_before_hours: i64,
    #[serde(default)]
    pub devices: Vec<IosDeviceRecord>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IosDeviceStatusView {
    pub udid: String,
    pub name: String,
    pub last_signed_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub remaining_seconds: i64,
    pub remaining_days: f64,
    pub lifecycle_state: String,
    pub auto_resign_enabled: bool,
    pub needs_resign: bool,
    pub last_status: String,
    pub last_error: Option<String>,
    pub history: Vec<ResignLogEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IosResignOverview {
    pub app_name: String,
    pub bundle_identifier: String,
    pub app_version: String,
    pub ipa_available: bool,
    pub ipa_size_bytes: u64,
    pub source_url: String,
    pub sidestore_add_url: String,
    pub sidestore_refresh_url: String,
    pub resign_backend: String,
    pub resign_before_hours: i64,
    pub devices: Vec<IosDeviceStatusView>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterDeviceRequest {
    pub udid: String,
    pub name: String,
    pub last_signed_at: Option<DateTime<Utc>>,
    pub auto_resign_enabled: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateResignSettingsRequest {
    pub app_version: Option<String>,
    pub bundle_identifier: Option<String>,
    pub ipa_path: Option<String>,
    pub resign_backend: Option<String>,
    pub sideloader_cli_path: Option<String>,
    pub resign_script_path: Option<String>,
    pub apple_id: Option<String>,
    pub resign_before_hours: Option<i64>,
}

#[derive(Clone)]
pub struct ResignManager {
    config: BridgeConfig,
    events: EventBus,
    state: Arc<RwLock<ResignConfigState>>,
}

impl ResignManager {
    pub fn new(config: BridgeConfig, events: EventBus) -> BridgeResult<Self> {
        let state_path = config.resign_state_path();
        let state = if state_path.exists() {
            let raw = fs::read_to_string(&state_path)?;
            serde_json::from_str::<ResignConfigState>(&raw)?
        } else {
            let default_state = ResignConfigState {
                app_name: "AntigravityMobile".into(),
                bundle_identifier: "com.layabubing.antigravitymobile".into(),
                app_version: "1.0.0".into(),
                min_os_version: "16.0".into(),
                ipa_path: config.default_ipa_path().to_string_lossy().to_string(),
                resign_backend: "sideloader_cli".into(),
                sideloader_cli_path: None,
                resign_script_path: None,
                apple_id: None,
                resign_before_hours: 48,
                devices: Vec::new(),
            };
            save_resign_state(&state_path, &default_state)?;
            default_state
        };

        Ok(Self {
            config,
            events,
            state: Arc::new(RwLock::new(state)),
        })
    }

    pub async fn overview(&self) -> IosResignOverview {
        let st = self.state.read().await.clone();
        let base_url = self.config.resolved_base_url();
        let source_url = format!("{base_url}/ios/source.json");
        let encoded_source =
            url::form_urlencoded::byte_serialize(source_url.as_bytes()).collect::<String>();
        let sidestore_add_url = format!("sidestore://source?url={encoded_source}");
        let sidestore_refresh_url = "sidestore://refresh".to_string();

        let ipa_meta = fs::metadata(&st.ipa_path).ok();
        let ipa_available = ipa_meta.as_ref().is_some_and(|m| m.is_file());
        let ipa_size_bytes = ipa_meta.map(|m| m.len()).unwrap_or(0);

        let now = Utc::now();
        let devices = st
            .devices
            .iter()
            .map(|d| build_device_view(d, st.resign_before_hours, now))
            .collect();

        IosResignOverview {
            app_name: st.app_name,
            bundle_identifier: st.bundle_identifier,
            app_version: st.app_version,
            ipa_available,
            ipa_size_bytes,
            source_url,
            sidestore_add_url,
            sidestore_refresh_url,
            resign_backend: st.resign_backend,
            resign_before_hours: st.resign_before_hours,
            devices,
        }
    }

    pub async fn build_altsource_json(&self) -> Value {
        let st = self.state.read().await.clone();
        let base_url = self.config.resolved_base_url();
        let ipa_size = fs::metadata(&st.ipa_path).map(|m| m.len()).unwrap_or(0);
        let download_url = format!("{base_url}/ios/AntigravityMobile.ipa");
        let icon_url = format!("{base_url}/ios/icon.png");

        json!({
            "name": "AntigravityMobile Self-Hosted Source",
            "identifier": format!("{}.source", st.bundle_identifier),
            "subtitle": "Control desktop Antigravity and monitor multi-account quotas",
            "description": "Official local and remote SideStore/AltStore source for AntigravityMobile.",
            "iconURL": icon_url,
            "website": base_url,
            "tintColor": "#2563EB",
            "featuredApps": [st.bundle_identifier],
            "apps": [
                {
                    "name": st.app_name,
                    "bundleIdentifier": st.bundle_identifier,
                    "developerName": "AntigravityMobile",
                    "subtitle": "Desktop Antigravity remote control and quota monitor",
                    "localizedDescription": "View real-time multi-account Antigravity quotas, inspect live desktop conversations, dispatch tasks remotely, and track 7-day iOS certificate renewal.",
                    "iconURL": icon_url,
                    "tintColor": "#2563EB",
                    "versions": [
                        {
                            "version": st.app_version,
                            "date": Utc::now().to_rfc3339(),
                            "localizedDescription": "AntigravityMobile iOS release build.",
                            "downloadURL": download_url,
                            "size": ipa_size,
                            "minOSVersion": st.min_os_version
                        }
                    ],
                    "appPermissions": {
                        "entitlements": [],
                        "privacy": {
                            "NSCameraUsageDescription": "Scan desktop bridge pairing QR codes",
                            "NSLocalNetworkUsageDescription": "Connect to your Antigravity desktop bridge over LAN"
                        }
                    }
                }
            ],
            "news": []
        })
    }

    pub async fn ipa_path(&self) -> PathBuf {
        PathBuf::from(self.state.read().await.ipa_path.clone())
    }

    pub async fn update_settings(
        &self,
        req: UpdateResignSettingsRequest,
    ) -> BridgeResult<IosResignOverview> {
        {
            let mut st = self.state.write().await;
            if let Some(v) = req.app_version.filter(|s| !s.trim().is_empty()) {
                st.app_version = v;
            }
            if let Some(v) = req.bundle_identifier.filter(|s| !s.trim().is_empty()) {
                st.bundle_identifier = v;
            }
            if let Some(v) = req.ipa_path.filter(|s| !s.trim().is_empty()) {
                st.ipa_path = v;
            }
            if let Some(v) = req.resign_backend.filter(|s| !s.trim().is_empty()) {
                if !matches!(
                    v.as_str(),
                    "sideloader_cli" | "altserver" | "sidestore_on_device"
                ) {
                    return Err(BridgeError::BadRequest(format!(
                        "unsupported resignBackend: {v}"
                    )));
                }
                st.resign_backend = v;
            }
            if req.sideloader_cli_path.is_some() {
                st.sideloader_cli_path = req.sideloader_cli_path.filter(|s| !s.trim().is_empty());
            }
            if req.resign_script_path.is_some() {
                st.resign_script_path = req.resign_script_path.filter(|s| !s.trim().is_empty());
            }
            if req.apple_id.is_some() {
                st.apple_id = req.apple_id.filter(|s| !s.trim().is_empty());
            }
            if let Some(hours) = req.resign_before_hours {
                if !(1..=167).contains(&hours) {
                    return Err(BridgeError::BadRequest(
                        "resignBeforeHours must be between 1 and 167".into(),
                    ));
                }
                st.resign_before_hours = hours;
            }
            save_resign_state(&self.config.resign_state_path(), &st)?;
        }

        let overview = self.overview().await;
        self.events.publish(BridgeEvent::ResignStatusUpdated {
            overview: overview.clone(),
            updated_at: Utc::now(),
        });
        Ok(overview)
    }

    pub async fn register_device(
        &self,
        req: RegisterDeviceRequest,
    ) -> BridgeResult<IosResignOverview> {
        let udid = req.udid.trim().to_string();
        if udid.is_empty() {
            return Err(BridgeError::BadRequest("device udid cannot be empty".into()));
        }
        let name = req.name.trim().to_string();
        if name.is_empty() {
            return Err(BridgeError::BadRequest("device name cannot be empty".into()));
        }

        let signed_at = req.last_signed_at.unwrap_or_else(Utc::now);
        let expires_at = signed_at + chrono::Duration::hours(SEVEN_DAYS_HOURS);

        {
            let mut st = self.state.write().await;
            if let Some(existing) = st.devices.iter_mut().find(|d| d.udid == udid) {
                existing.name = name;
                existing.last_signed_at = signed_at;
                existing.expires_at = expires_at;
                if let Some(enabled) = req.auto_resign_enabled {
                    existing.auto_resign_enabled = enabled;
                }
                existing.last_status = "registered".into();
                existing.last_error = None;
            } else {
                st.devices.push(IosDeviceRecord {
                    udid,
                    name,
                    last_signed_at: signed_at,
                    expires_at,
                    auto_resign_enabled: req.auto_resign_enabled.unwrap_or(true),
                    last_status: "registered".into(),
                    last_error: None,
                    history: Vec::new(),
                });
            }
            save_resign_state(&self.config.resign_state_path(), &st)?;
        }

        let overview = self.overview().await;
        self.events.publish(BridgeEvent::ResignStatusUpdated {
            overview: overview.clone(),
            updated_at: Utc::now(),
        });
        Ok(overview)
    }

    pub async fn mark_device_refreshed(&self, udid: &str) -> BridgeResult<IosResignOverview> {
        let now = Utc::now();
        {
            let mut st = self.state.write().await;
            let device = st
                .devices
                .iter_mut()
                .find(|d| d.udid == udid)
                .ok_or_else(|| BridgeError::NotFound(format!("iOS device not found: {udid}")))?;
            device.last_signed_at = now;
            device.expires_at = now + chrono::Duration::hours(SEVEN_DAYS_HOURS);
            device.last_status = "refreshed".into();
            device.last_error = None;
            device.history.insert(
                0,
                ResignLogEntry {
                    timestamp: now,
                    backend: "sidestore_on_device".into(),
                    success: true,
                    message: "Confirmed 7-day refresh from iOS client".into(),
                },
            );
            device.history.truncate(20);
            save_resign_state(&self.config.resign_state_path(), &st)?;
        }

        let overview = self.overview().await;
        self.events.publish(BridgeEvent::ResignStatusUpdated {
            overview: overview.clone(),
            updated_at: now,
        });
        Ok(overview)
    }

    pub async fn trigger_resign(&self, udid: &str) -> BridgeResult<IosResignOverview> {
        let st_snapshot = self.state.read().await.clone();
        if !st_snapshot.devices.iter().any(|d| d.udid == udid) {
            return Err(BridgeError::NotFound(format!(
                "iOS device not found: {udid}"
            )));
        }

        let ipa = PathBuf::from(&st_snapshot.ipa_path);
        if !ipa.exists() {
            let err_msg = format!("IPA file not found at {}", ipa.display());
            self.record_resign_result(udid, &st_snapshot.resign_backend, false, &err_msg)
                .await?;
            return Err(BridgeError::BadRequest(err_msg));
        }

        let exec_res = execute_resign_backend(&st_snapshot, udid, &ipa).await;
        match exec_res {
            Ok(msg) => {
                self.record_resign_result(udid, &st_snapshot.resign_backend, true, &msg)
                    .await?;
                Ok(self.overview().await)
            }
            Err(err) => {
                let msg = err.to_string();
                self.record_resign_result(udid, &st_snapshot.resign_backend, false, &msg)
                    .await?;
                Err(err)
            }
        }
    }

    async fn record_resign_result(
        &self,
        udid: &str,
        backend: &str,
        success: bool,
        message: &str,
    ) -> BridgeResult<()> {
        let now = Utc::now();
        {
            let mut st = self.state.write().await;
            if let Some(device) = st.devices.iter_mut().find(|d| d.udid == udid) {
                if success {
                    device.last_signed_at = now;
                    device.expires_at = now + chrono::Duration::hours(SEVEN_DAYS_HOURS);
                    device.last_status = "resigned".into();
                    device.last_error = None;
                } else {
                    device.last_status = "failed".into();
                    device.last_error = Some(message.to_string());
                }
                device.history.insert(
                    0,
                    ResignLogEntry {
                        timestamp: now,
                        backend: backend.to_string(),
                        success,
                        message: message.to_string(),
                    },
                );
                device.history.truncate(20);
            }
            save_resign_state(&self.config.resign_state_path(), &st)?;
        }

        let overview = self.overview().await;
        self.events.publish(BridgeEvent::ResignStatusUpdated {
            overview,
            updated_at: now,
        });
        Ok(())
    }

    pub fn spawn_scheduler(self) {
        tokio::spawn(async move {
            info!("iOS 7-day auto-resign scheduler started (check interval: 15 minutes)");
            loop {
                tokio::time::sleep(Duration::from_secs(15 * 60)).await;
                let overview = self.overview().await;
                for dev in overview.devices {
                    if dev.auto_resign_enabled && dev.needs_resign {
                        info!(
                            udid = %dev.udid,
                            remaining_days = dev.remaining_days,
                            "device entered auto-resign window; executing resign"
                        );
                        if let Err(err) = self.trigger_resign(&dev.udid).await {
                            warn!(udid = %dev.udid, error = %err, "scheduled iOS auto-resign failed");
                        }
                    }
                }
            }
        });
    }
}

pub fn build_device_view(
    d: &IosDeviceRecord,
    resign_before_hours: i64,
    now: DateTime<Utc>,
) -> IosDeviceStatusView {
    let remaining_seconds = d.expires_at.signed_duration_since(now).num_seconds();
    let remaining_days = (remaining_seconds as f64 / 86400.0).max(0.0);
    let threshold_seconds = resign_before_hours * 3600;

    let lifecycle_state = if remaining_seconds <= 0 {
        "expired"
    } else if remaining_seconds <= threshold_seconds {
        "expiring_soon"
    } else {
        "valid"
    }
    .to_string();

    IosDeviceStatusView {
        udid: d.udid.clone(),
        name: d.name.clone(),
        last_signed_at: d.last_signed_at,
        expires_at: d.expires_at,
        remaining_seconds: remaining_seconds.max(0),
        remaining_days: (remaining_days * 100.0).round() / 100.0,
        lifecycle_state,
        auto_resign_enabled: d.auto_resign_enabled,
        needs_resign: remaining_seconds <= threshold_seconds,
        last_status: d.last_status.clone(),
        last_error: d.last_error.clone(),
        history: d.history.clone(),
    }
}

async fn execute_resign_backend(
    state: &ResignConfigState,
    udid: &str,
    ipa: &Path,
) -> BridgeResult<String> {
    if let Some(script_path) = &state.resign_script_path {
        let mut cmd = if cfg!(windows) {
            let mut c = Command::new("powershell");
            c.args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                script_path,
                "-Udid",
                udid,
                "-IpaPath",
                &ipa.to_string_lossy(),
                "-Backend",
                &state.resign_backend,
            ]);
            c
        } else {
            let mut c = Command::new(script_path);
            c.args([udid, &ipa.to_string_lossy(), &state.resign_backend]);
            c
        };

        let out = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).output().await?;
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if !out.status.success() {
            return Err(BridgeError::Internal(format!(
                "resign script failed: stderr={stderr}, stdout={stdout}"
            )));
        }
        return Ok(if stdout.is_empty() {
            "Resign script completed successfully".into()
        } else {
            stdout
        });
    }

    match state.resign_backend.as_str() {
        "sideloader_cli" => {
            let cli = state
                .sideloader_cli_path
                .as_deref()
                .unwrap_or("sideloader-cli");
            let mut cmd = Command::new(cli);
            cmd.args(["install", "--udid", udid, &ipa.to_string_lossy()]);
            if let Some(apple_id) = &state.apple_id {
                cmd.args(["--apple-id", apple_id]);
            }
            let out = cmd
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .output()
                .await
                .map_err(|e| {
                    BridgeError::Internal(format!(
                        "failed to launch sideloader-cli ({cli}): {e}"
                    ))
                })?;
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if !out.status.success() {
                return Err(BridgeError::Internal(format!(
                    "sideloader-cli failed: stderr={stderr}, stdout={stdout}"
                )));
            }
            Ok(if stdout.is_empty() {
                "sideloader-cli completed install and resign".into()
            } else {
                stdout
            })
        }
        "altserver" => Err(BridgeError::BadRequest(
            "altserver backend requires resignScriptPath pointing to scripts/ios-auto-resign.ps1"
                .into(),
        )),
        "sidestore_on_device" => Err(BridgeError::BadRequest(
            "sidestore_on_device refreshes on iOS directly via SideStore + Shortcuts; call /mark-refreshed after refresh"
                .into(),
        )),
        other => Err(BridgeError::BadRequest(format!(
            "unsupported resignBackend: {other}"
        ))),
    }
}

fn save_resign_state(path: &Path, state: &ResignConfigState) -> BridgeResult<()> {
    ensure_parent_dir(path)?;
    fs::write(path, serde_json::to_string_pretty(state)?)?;
    Ok(())
}
