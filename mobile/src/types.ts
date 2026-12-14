export interface BridgeCredentials {
  baseUrl: string;
  token: string;
}

export interface AntigravityStatus {
  connected: boolean;
  address: string | null;
  lsVersion: string | null;
  discoverySource: string | null;
  error: string | null;
}

export interface BridgeHealth {
  service: string;
  version: string;
  serverTime: string;
  antigravity: AntigravityStatus;
  accountCount: number;
  iosDeviceCount: number;
}

export interface ModelQuotaInfo {
  modelId: string;
  displayName: string;
  remainingFraction: number;
  remainingPercent: number;
  resetTime: string | null;
  status: 'healthy' | 'warning' | 'rate_limited' | string;
}

export interface AccountQuotaSnapshot {
  id: string;
  email: string;
  label: string | null;
  tier: string;
  projectId: string | null;
  status: 'healthy' | 'warning' | 'rate_limited' | 'pending' | 'error' | string;
  minRemainingPercent: number | null;
  models: ModelQuotaInfo[];
  lastCheckedAt: string | null;
  lastError: string | null;
}

export interface ConversationMetadata {
  createTime?: string;
  projectId?: string;
  environmentId?: string;
  parentConversationId?: string;
  rootConversationId?: string;
  tags?: string[];
}

export interface ConversationAnnotations {
  title?: string;
  tags?: string[];
  archived?: boolean;
  pinned?: boolean;
  starred?: boolean;
  conversationGroupId?: string;
}

export interface ConversationState {
  summary?: string;
  runState?: 'RUN_STATE_IDLE' | 'RUN_STATE_RUNNING' | 'RUN_STATE_CANCELLING' | string;
  updateTime?: string;
}

export interface Conversation {
  id: string;
  metadata?: ConversationMetadata;
  annotations: ConversationAnnotations;
  state: ConversationState;
}

export interface ListConversationsResponse {
  conversations: Conversation[];
  nextPageToken?: string;
}

export interface TranscriptToolCall {
  name: string;
  args: unknown;
}

export interface TranscriptMessage {
  stepIndex: number;
  role: 'user' | 'assistant' | 'tool' | 'system' | 'other' | string;
  entryType: string;
  status: string;
  createdAt: string | null;
  text: string | null;
  thinking: string | null;
  model: string | null;
  toolCalls: TranscriptToolCall[];
  inputTokens: number | null;
  outputTokens: number | null;
}

export interface ResignLogEntry {
  timestamp: string;
  backend: string;
  success: boolean;
  message: string;
}

export interface IosDeviceStatusView {
  udid: string;
  name: string;
  lastSignedAt: string;
  expiresAt: string;
  remainingSeconds: number;
  remainingDays: number;
  lifecycleState: 'valid' | 'expiring_soon' | 'expired' | string;
  autoResignEnabled: boolean;
  needsResign: boolean;
  lastStatus: string;
  lastError: string | null;
  history: ResignLogEntry[];
}

export interface IosResignOverview {
  appName: string;
  bundleIdentifier: string;
  appVersion: string;
  ipaAvailable: boolean;
  ipaSizeBytes: number;
  sourceUrl: string;
  sidestoreAddUrl: string;
  sidestoreRefreshUrl: string;
  resignBackend: string;
  resignBeforeHours: number;
  devices: IosDeviceStatusView[];
}

export type BridgeEvent =
  | {
      type: 'quota_updated';
      payload: { accounts: AccountQuotaSnapshot[]; updated_at: string };
    }
  | {
      type: 'conversations_updated';
      payload: { updated_at: string };
    }
  | {
      type: 'transcript_updated';
      payload: { conversation_id: string; updated_at: string };
    }
  | {
      type: 'resign_status_updated';
      payload: { overview: IosResignOverview; updated_at: string };
    }
  | {
      type: 'heartbeat';
      payload: { server_time: string };
    };
