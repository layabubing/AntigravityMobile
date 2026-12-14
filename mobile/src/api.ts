import type {
  AccountQuotaSnapshot,
  BridgeCredentials,
  BridgeEvent,
  BridgeHealth,
  Conversation,
  IosResignOverview,
  ListConversationsResponse,
  TranscriptMessage,
} from './types';

export class BridgeApiError extends Error {
  readonly status: number;

  constructor(status: number, message: string) {
    super(message);
    this.name = 'BridgeApiError';
    this.status = status;
  }
}

export function normalizeBaseUrl(raw: string): string {
  const trimmed = raw.trim().replace(/\/+$/, '');
  if (!trimmed) {
    throw new Error('Bridge URL cannot be empty');
  }
  if (!/^https?:\/\//i.test(trimmed)) {
    return `http://${trimmed}`;
  }
  return trimmed;
}

export function parsePairingUri(raw: string): BridgeCredentials {
  const input = raw.trim();
  const parsed = new URL(input);
  if (parsed.protocol !== 'antigravitymobile:') {
    throw new Error(`Unsupported pairing protocol: ${parsed.protocol}`);
  }
  const urlParam = parsed.searchParams.get('url');
  const tokenParam = parsed.searchParams.get('token');
  if (!urlParam || !tokenParam) {
    throw new Error('Pairing URI must include url and token query parameters');
  }
  return {
    baseUrl: normalizeBaseUrl(urlParam),
    token: tokenParam.trim(),
  };
}

export function buildWebSocketUrl(creds: BridgeCredentials): string {
  const base = normalizeBaseUrl(creds.baseUrl);
  const wsBase = base.replace(/^http:\/\//i, 'ws://').replace(/^https:\/\//i, 'wss://');
  return `${wsBase}/ws?token=${encodeURIComponent(creds.token)}`;
}

export class BridgeApiClient {
  private readonly baseUrl: string;
  private readonly token: string;

  constructor(creds: BridgeCredentials) {
    this.baseUrl = normalizeBaseUrl(creds.baseUrl);
    this.token = creds.token;
  }

  private async request<T>(path: string, init?: RequestInit): Promise<T> {
    const headers: Record<string, string> = {
      Authorization: `Bearer ${this.token}`,
      'Content-Type': 'application/json',
      ...(init?.headers as Record<string, string> | undefined),
    };

    const resp = await fetch(`${this.baseUrl}${path}`, {
      ...init,
      headers,
    });

    const text = await resp.text();
    if (!resp.ok) {
      let message = `HTTP ${resp.status}`;
      try {
        const errObj = JSON.parse(text) as { error?: string };
        if (errObj.error) {
          message = errObj.error;
        }
      } catch {
        if (text.trim()) {
          message = text.trim();
        }
      }
      throw new BridgeApiError(resp.status, message);
    }

    if (!text.trim()) {
      return {} as T;
    }
    return JSON.parse(text) as T;
  }

  async measureHealth(): Promise<{ health: BridgeHealth; latencyMs: number }> {
    const start = Date.now();
    const health = await this.request<BridgeHealth>('/api/health');
    return { health, latencyMs: Date.now() - start };
  }

  async listAccounts(): Promise<AccountQuotaSnapshot[]> {
    const res = await this.request<{ accounts: AccountQuotaSnapshot[] }>('/api/accounts');
    return res.accounts;
  }

  async refreshAllAccounts(): Promise<AccountQuotaSnapshot[]> {
    const res = await this.request<{ accounts: AccountQuotaSnapshot[] }>('/api/accounts/refresh', {
      method: 'POST',
    });
    return res.accounts;
  }

  async refreshAccount(accountId: string): Promise<AccountQuotaSnapshot> {
    return this.request<AccountQuotaSnapshot>(
      `/api/accounts/${encodeURIComponent(accountId)}/refresh`,
      { method: 'POST' },
    );
  }

  async importAccount(payload: {
    email?: string;
    label?: string;
    refreshToken: string;
    oauthClientId?: string;
    oauthClientSecret?: string;
    projectId?: string;
  }): Promise<AccountQuotaSnapshot> {
    return this.request<AccountQuotaSnapshot>('/api/accounts/import', {
      method: 'POST',
      body: JSON.stringify(payload),
    });
  }

  async startOAuthFlow(payload: {
    label?: string;
    oauthClientId?: string;
    oauthClientSecret?: string;
  }): Promise<{ state: string; authUrl: string; redirectUri: string }> {
    return this.request('/api/accounts/oauth/start', {
      method: 'POST',
      body: JSON.stringify(payload),
    });
  }

  async deleteAccount(accountId: string): Promise<void> {
    await this.request(`/api/accounts/${encodeURIComponent(accountId)}`, {
      method: 'DELETE',
    });
  }

  async listConversations(options?: {
    pageSize?: number;
    includeArchived?: boolean;
    pageToken?: string;
  }): Promise<ListConversationsResponse> {
    const params = new URLSearchParams();
    params.set('pageSize', String(options?.pageSize ?? 50));
    params.set('includeArchived', String(options?.includeArchived ?? false));
    if (options?.pageToken) {
      params.set('pageToken', options.pageToken);
    }
    return this.request<ListConversationsResponse>(`/api/conversations?${params.toString()}`);
  }

  async getConversation(conversationId: string): Promise<Conversation> {
    return this.request<Conversation>(`/api/conversations/${encodeURIComponent(conversationId)}`);
  }

  async createConversation(payload: {
    title?: string;
    model?: string;
    prompt: string;
    tags?: string[];
  }): Promise<Conversation> {
    return this.request<Conversation>('/api/conversations', {
      method: 'POST',
      body: JSON.stringify(payload),
    });
  }

  async updateConversation(
    conversationId: string,
    payload: {
      title?: string;
      archived?: boolean;
      pinned?: boolean;
      starred?: boolean;
    },
  ): Promise<Conversation> {
    return this.request<Conversation>(`/api/conversations/${encodeURIComponent(conversationId)}`, {
      method: 'PATCH',
      body: JSON.stringify(payload),
    });
  }

  async deleteConversation(conversationId: string): Promise<void> {
    await this.request(`/api/conversations/${encodeURIComponent(conversationId)}`, {
      method: 'DELETE',
    });
  }

  async getTranscript(
    conversationId: string,
    options?: { limit?: number; includeToolOutputs?: boolean },
  ): Promise<{ conversationId: string; messages: TranscriptMessage[] }> {
    const params = new URLSearchParams();
    if (options?.limit) {
      params.set('limit', String(options.limit));
    }
    params.set('includeToolOutputs', String(options?.includeToolOutputs ?? false));
    return this.request(
      `/api/conversations/${encodeURIComponent(conversationId)}/transcript?${params.toString()}`,
    );
  }

  async sendMessage(
    conversationId: string,
    payload: { content: string; model?: string; title?: string },
  ): Promise<{ sent: boolean; conversationId: string; output: string }> {
    return this.request(
      `/api/conversations/${encodeURIComponent(conversationId)}/messages`,
      {
        method: 'POST',
        body: JSON.stringify(payload),
      },
    );
  }

  async getIosResignOverview(): Promise<IosResignOverview> {
    return this.request<IosResignOverview>('/api/ios/resign');
  }

  async registerIosDevice(payload: {
    udid: string;
    name: string;
    autoResignEnabled?: boolean;
  }): Promise<IosResignOverview> {
    return this.request<IosResignOverview>('/api/ios/devices', {
      method: 'POST',
      body: JSON.stringify(payload),
    });
  }

  async triggerIosResign(udid: string): Promise<IosResignOverview> {
    return this.request<IosResignOverview>(
      `/api/ios/devices/${encodeURIComponent(udid)}/resign`,
      { method: 'POST' },
    );
  }

  async markIosDeviceRefreshed(udid: string): Promise<IosResignOverview> {
    return this.request<IosResignOverview>(
      `/api/ios/devices/${encodeURIComponent(udid)}/mark-refreshed`,
      { method: 'POST' },
    );
  }
}

export class BridgeRealtimeClient {
  private readonly creds: BridgeCredentials;
  private readonly onEvent: (event: BridgeEvent) => void;
  private readonly onStatusChange: (connected: boolean) => void;
  private socket: WebSocket | null = null;
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private closed = false;

  constructor(
    creds: BridgeCredentials,
    onEvent: (event: BridgeEvent) => void,
    onStatusChange: (connected: boolean) => void,
  ) {
    this.creds = creds;
    this.onEvent = onEvent;
    this.onStatusChange = onStatusChange;
  }

  connect(): void {
    this.closed = false;
    this.openSocket();
  }

  disconnect(): void {
    this.closed = true;
    if (this.reconnectTimer) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
    if (this.socket) {
      this.socket.close();
      this.socket = null;
    }
    this.onStatusChange(false);
  }

  private openSocket(): void {
    if (this.closed) {
      return;
    }
    const url = buildWebSocketUrl(this.creds);
    const ws = new WebSocket(url);
    this.socket = ws;

    ws.onopen = () => {
      this.onStatusChange(true);
    };

    ws.onmessage = (msg) => {
      if (typeof msg.data !== 'string') {
        return;
      }
      try {
        const parsed = JSON.parse(msg.data) as BridgeEvent;
        this.onEvent(parsed);
      } catch {
        // Ignore malformed frame
      }
    };

    ws.onerror = () => {
      this.onStatusChange(false);
    };

    ws.onclose = () => {
      this.onStatusChange(false);
      if (!this.closed) {
        this.reconnectTimer = setTimeout(() => this.openSocket(), 3000);
      }
    };
  }
}
