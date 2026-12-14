use std::{
    fs,
    net::{IpAddr, SocketAddr, UdpSocket},
    path::{Path, PathBuf},
};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::RngCore;
use serde::{Deserialize, Serialize};

use crate::error::{BridgeError, BridgeResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeConfig {
    pub host: String,
    pub port: u16,
    pub auth_token: String,
    pub data_dir: PathBuf,
    pub antigravity_app_data_dir: PathBuf,
    pub quota_poll_interval_secs: u64,
    pub public_base_url: Option<String>,
    pub oauth_client_id: Option<String>,
    pub oauth_client_secret: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedConfig {
    auth_token: String,
    public_base_url: Option<String>,
    oauth_client_id: Option<String>,
    oauth_client_secret: Option<String>,
}

impl BridgeConfig {
    pub fn load_or_create() -> BridgeResult<Self> {
        let data_dir = match std::env::var("ANTIGRAVITY_MOBILE_DATA_DIR") {
            Ok(dir) if !dir.trim().is_empty() => PathBuf::from(dir),
            _ => std::env::current_dir()?.join("data"),
        };
        Self::load_or_create_in(data_dir)
    }

    pub fn load_or_create_in(data_dir: PathBuf) -> BridgeResult<Self> {
        fs::create_dir_all(&data_dir)?;

        let host = std::env::var("ANTIGRAVITY_MOBILE_HOST").unwrap_or_else(|_| "0.0.0.0".into());
        let port = match std::env::var("ANTIGRAVITY_MOBILE_PORT") {
            Ok(raw) => raw
                .parse::<u16>()
                .map_err(|e| BridgeError::BadRequest(format!("invalid port {raw}: {e}")))?,
            Err(_) => 18790,
        };
        let quota_poll_interval_secs = match std::env::var("ANTIGRAVITY_MOBILE_QUOTA_POLL_SECS") {
            Ok(raw) => raw.parse::<u64>().map_err(|e| {
                BridgeError::BadRequest(format!("invalid quota poll interval {raw}: {e}"))
            })?,
            Err(_) => 60,
        };

        let antigravity_app_data_dir = match std::env::var("ANTIGRAVITY_APP_DATA_DIR") {
            Ok(dir) if !dir.trim().is_empty() => PathBuf::from(dir),
            _ => dirs::home_dir()
                .ok_or_else(|| BridgeError::Internal("unable to resolve home directory".into()))?
                .join(".gemini")
                .join("antigravity"),
        };

        let config_path = data_dir.join("bridge-config.local.json");
        let persisted = if config_path.exists() {
            let content = fs::read_to_string(&config_path)?;
            serde_json::from_str::<PersistedConfig>(&content)?
        } else {
            let created = PersistedConfig {
                auth_token: generate_random_token(),
                public_base_url: None,
                oauth_client_id: None,
                oauth_client_secret: None,
            };
            let serialized = serde_json::to_string_pretty(&created)?;
            fs::write(&config_path, serialized)?;
            created
        };

        let auth_token = std::env::var("ANTIGRAVITY_MOBILE_TOKEN")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(persisted.auth_token);

        let public_base_url = std::env::var("ANTIGRAVITY_MOBILE_PUBLIC_URL")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or(persisted.public_base_url);

        let oauth_client_id = std::env::var("ANTIGRAVITY_OAUTH_CLIENT_ID")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or(persisted.oauth_client_id);

        let oauth_client_secret = std::env::var("ANTIGRAVITY_OAUTH_CLIENT_SECRET")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or(persisted.oauth_client_secret);

        Ok(Self {
            host,
            port,
            auth_token,
            data_dir,
            antigravity_app_data_dir,
            quota_poll_interval_secs,
            public_base_url,
            oauth_client_id,
            oauth_client_secret,
        })
    }

    pub fn bind_addr(&self) -> BridgeResult<SocketAddr> {
        format!("{}:{}", self.host, self.port)
            .parse::<SocketAddr>()
            .map_err(|e| BridgeError::BadRequest(format!("invalid bind address: {e}")))
    }

    pub fn resolved_base_url(&self) -> String {
        if let Some(url) = &self.public_base_url {
            return url.trim_end_matches('/').to_string();
        }
        let lan_ip = detect_lan_ip().unwrap_or_else(|| "127.0.0.1".to_string());
        format!("http://{}:{}", lan_ip, self.port)
    }

    pub fn pairing_uri(&self) -> String {
        let base = self.resolved_base_url();
        let encoded_url = url::form_urlencoded::byte_serialize(base.as_bytes()).collect::<String>();
        let encoded_token =
            url::form_urlencoded::byte_serialize(self.auth_token.as_bytes()).collect::<String>();
        format!("antigravitymobile://pair?url={encoded_url}&token={encoded_token}")
    }

    pub fn master_key_path(&self) -> PathBuf {
        self.data_dir.join("bridge-master.key")
    }

    pub fn accounts_store_path(&self) -> PathBuf {
        self.data_dir.join("accounts.enc.json")
    }

    pub fn resign_state_path(&self) -> PathBuf {
        self.data_dir.join("resign-state.json")
    }

    pub fn default_ipa_path(&self) -> PathBuf {
        self.data_dir.join("AntigravityMobile.ipa")
    }

    pub fn antigravity_brain_dir(&self) -> PathBuf {
        self.antigravity_app_data_dir.join("brain")
    }

    pub fn antigravity_daemon_dir(&self) -> PathBuf {
        self.antigravity_app_data_dir.join("daemon")
    }

    pub fn antigravity_bin_dir(&self) -> PathBuf {
        self.antigravity_app_data_dir.join("bin")
    }
}

pub fn generate_random_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn detect_lan_ip() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    let addr = socket.local_addr().ok()?;
    match addr.ip() {
        IpAddr::V4(v4) if !v4.is_loopback() => Some(v4.to_string()),
        _ => None,
    }
}

pub fn ensure_parent_dir(path: &Path) -> BridgeResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    Ok(())
}
