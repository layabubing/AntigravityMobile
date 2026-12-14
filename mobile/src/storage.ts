import { Platform } from 'react-native';
import * as SecureStore from 'expo-secure-store';

import type { BridgeCredentials } from './types';

const CREDS_KEY = 'antigravity_mobile_bridge_creds_v1';

export async function saveCredentials(creds: BridgeCredentials): Promise<void> {
  const payload = JSON.stringify(creds);
  if (Platform.OS === 'web') {
    window.localStorage.setItem(CREDS_KEY, payload);
    return;
  }
  await SecureStore.setItemAsync(CREDS_KEY, payload);
}

export async function loadCredentials(): Promise<BridgeCredentials | null> {
  let raw: string | null = null;
  if (Platform.OS === 'web') {
    raw = window.localStorage.getItem(CREDS_KEY);
  } else {
    raw = await SecureStore.getItemAsync(CREDS_KEY);
  }
  if (!raw) {
    return null;
  }
  const parsed = JSON.parse(raw) as Partial<BridgeCredentials>;
  if (!parsed.baseUrl || !parsed.token) {
    return null;
  }
  return { baseUrl: parsed.baseUrl, token: parsed.token };
}

export async function clearCredentials(): Promise<void> {
  if (Platform.OS === 'web') {
    window.localStorage.removeItem(CREDS_KEY);
    return;
  }
  await SecureStore.deleteItemAsync(CREDS_KEY);
}
