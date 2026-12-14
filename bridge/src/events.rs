use chrono::{DateTime, Utc};
use serde::Serialize;
use tokio::sync::broadcast;

use crate::{quota::AccountQuotaSnapshot, resign::IosResignOverview};

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", content = "payload", rename_all = "snake_case")]
pub enum BridgeEvent {
    QuotaUpdated {
        accounts: Vec<AccountQuotaSnapshot>,
        updated_at: DateTime<Utc>,
    },
    ConversationsUpdated {
        updated_at: DateTime<Utc>,
    },
    TranscriptUpdated {
        conversation_id: String,
        updated_at: DateTime<Utc>,
    },
    ResignStatusUpdated {
        overview: IosResignOverview,
        updated_at: DateTime<Utc>,
    },
    Heartbeat {
        server_time: DateTime<Utc>,
    },
}

#[derive(Clone)]
pub struct EventBus {
    sender: broadcast::Sender<BridgeEvent>,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity);
        Self { sender }
    }

    pub fn publish(&self, event: BridgeEvent) {
        let _ = self.sender.send(event);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<BridgeEvent> {
        self.sender.subscribe()
    }
}
