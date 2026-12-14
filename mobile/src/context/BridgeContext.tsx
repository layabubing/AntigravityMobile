import React, {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react';

import { BridgeApiClient, BridgeRealtimeClient } from '../api';
import {
  notifyTaskCompleted,
  scheduleSevenDayExpiryReminders,
} from '../notifications';
import { clearCredentials, loadCredentials, saveCredentials } from '../storage';
import type {
  AccountQuotaSnapshot,
  BridgeCredentials,
  BridgeEvent,
  BridgeHealth,
  Conversation,
  IosResignOverview,
} from '../types';

interface BridgeContextValue {
  credentials: BridgeCredentials | null;
  client: BridgeApiClient | null;
  wsConnected: boolean;
  health: BridgeHealth | null;
  latencyMs: number | null;
  accounts: AccountQuotaSnapshot[];
  conversations: Conversation[];
  resignOverview: IosResignOverview | null;
  loading: boolean;
  error: string | null;
  transcriptRevisionMap: Record<string, number>;
  connect: (creds: BridgeCredentials) => Promise<void>;
  disconnect: () => Promise<void>;
  refreshAll: () => Promise<void>;
  refreshAccounts: () => Promise<void>;
  refreshConversations: () => Promise<void>;
  refreshResignOverview: () => Promise<void>;
}

const BridgeContext = createContext<BridgeContextValue | null>(null);

export function BridgeProvider({ children }: { children: React.ReactNode }) {
  const [credentials, setCredentials] = useState<BridgeCredentials | null>(null);
  const [wsConnected, setWsConnected] = useState(false);
  const [health, setHealth] = useState<BridgeHealth | null>(null);
  const [latencyMs, setLatencyMs] = useState<number | null>(null);
  const [accounts, setAccounts] = useState<AccountQuotaSnapshot[]>([]);
  const [conversations, setConversations] = useState<Conversation[]>([]);
  const [resignOverview, setResignOverview] = useState<IosResignOverview | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [transcriptRevisionMap, setTranscriptRevisionMap] = useState<Record<string, number>>({});

  const prevRunStatesRef = useRef<Record<string, string>>({});
  const realtimeRef = useRef<BridgeRealtimeClient | null>(null);

  const client = useMemo(
    () => (credentials ? new BridgeApiClient(credentials) : null),
    [credentials],
  );

  const refreshConversations = useCallback(async () => {
    if (!client) {
      return;
    }
    const res = await client.listConversations({ pageSize: 50, includeArchived: false });
    const nextRunStates: Record<string, string> = {};
    for (const conv of res.conversations) {
      const state = conv.state.runState ?? 'RUN_STATE_IDLE';
      const prev = prevRunStatesRef.current[conv.id];
      if (prev === 'RUN_STATE_RUNNING' && state === 'RUN_STATE_IDLE') {
        const title = conv.annotations.title || conv.state.summary || conv.id;
        void notifyTaskCompleted(title);
      }
      nextRunStates[conv.id] = state;
    }
    prevRunStatesRef.current = nextRunStates;
    setConversations(res.conversations);
  }, [client]);

  const refreshAccounts = useCallback(async () => {
    if (!client) {
      return;
    }
    const list = await client.listAccounts();
    setAccounts(list);
  }, [client]);

  const refreshResignOverview = useCallback(async () => {
    if (!client) {
      return;
    }
    const overview = await client.getIosResignOverview();
    setResignOverview(overview);
    if (overview.devices.length > 0) {
      void scheduleSevenDayExpiryReminders(overview.devices[0]);
    }
  }, [client]);

  const refreshAll = useCallback(async () => {
    if (!client) {
      return;
    }
    setError(null);
    const [{ health: h, latencyMs: lat }, accs, convs, resign] = await Promise.all([
      client.measureHealth(),
      client.listAccounts(),
      client.listConversations({ pageSize: 50, includeArchived: false }),
      client.getIosResignOverview(),
    ]);
    setHealth(h);
    setLatencyMs(lat);
    setAccounts(accs);
    setConversations(convs.conversations);
    setResignOverview(resign);
    const states: Record<string, string> = {};
    for (const c of convs.conversations) {
      states[c.id] = c.state.runState ?? 'RUN_STATE_IDLE';
    }
    prevRunStatesRef.current = states;
    if (resign.devices.length > 0) {
      void scheduleSevenDayExpiryReminders(resign.devices[0]);
    }
  }, [client]);

  useEffect(() => {
    let active = true;
    loadCredentials()
      .then((saved) => {
        if (active && saved) {
          setCredentials(saved);
        }
      })
      .finally(() => {
        if (active) {
          setLoading(false);
        }
      });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    if (!credentials || !client) {
      if (realtimeRef.current) {
        realtimeRef.current.disconnect();
        realtimeRef.current = null;
      }
      setWsConnected(false);
      return;
    }

    refreshAll().catch((err: unknown) => {
      setError(err instanceof Error ? err.message : String(err));
    });

    const handleEvent = (event: BridgeEvent) => {
      switch (event.type) {
        case 'quota_updated':
          setAccounts(event.payload.accounts);
          break;
        case 'conversations_updated':
          refreshConversations().catch(() => {});
          break;
        case 'transcript_updated':
          setTranscriptRevisionMap((prev) => ({
            ...prev,
            [event.payload.conversation_id]: (prev[event.payload.conversation_id] ?? 0) + 1,
          }));
          break;
        case 'resign_status_updated':
          setResignOverview(event.payload.overview);
          if (event.payload.overview.devices.length > 0) {
            void scheduleSevenDayExpiryReminders(event.payload.overview.devices[0]);
          }
          break;
        case 'heartbeat':
          break;
      }
    };

    const rt = new BridgeRealtimeClient(credentials, handleEvent, setWsConnected);
    realtimeRef.current = rt;
    rt.connect();

    return () => {
      rt.disconnect();
      realtimeRef.current = null;
    };
  }, [credentials, client, refreshAll, refreshConversations]);

  const connect = useCallback(async (creds: BridgeCredentials) => {
    const testClient = new BridgeApiClient(creds);
    const { health: h, latencyMs: lat } = await testClient.measureHealth();
    await saveCredentials(creds);
    setHealth(h);
    setLatencyMs(lat);
    setError(null);
    setCredentials(creds);
  }, []);

  const disconnect = useCallback(async () => {
    await clearCredentials();
    setCredentials(null);
    setHealth(null);
    setLatencyMs(null);
    setAccounts([]);
    setConversations([]);
    setResignOverview(null);
    setError(null);
  }, []);

  const value = useMemo<BridgeContextValue>(
    () => ({
      credentials,
      client,
      wsConnected,
      health,
      latencyMs,
      accounts,
      conversations,
      resignOverview,
      loading,
      error,
      transcriptRevisionMap,
      connect,
      disconnect,
      refreshAll,
      refreshAccounts,
      refreshConversations,
      refreshResignOverview,
    }),
    [
      credentials,
      client,
      wsConnected,
      health,
      latencyMs,
      accounts,
      conversations,
      resignOverview,
      loading,
      error,
      transcriptRevisionMap,
      connect,
      disconnect,
      refreshAll,
      refreshAccounts,
      refreshConversations,
      refreshResignOverview,
    ],
  );

  return <BridgeContext.Provider value={value}>{children}</BridgeContext.Provider>;
}

export function useBridge(): BridgeContextValue {
  const ctx = useContext(BridgeContext);
  if (!ctx) {
    throw new Error('useBridge must be used within BridgeProvider');
  }
  return ctx;
}
