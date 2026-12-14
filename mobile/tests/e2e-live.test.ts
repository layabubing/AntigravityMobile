import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

import { BridgeApiClient, buildWebSocketUrl } from '../src/api.ts';
import type { BridgeEvent } from '../src/types.ts';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..', '..');

async function waitForServer(url: string, timeoutMs = 15000): Promise<void> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const resp = await fetch(`${url}/ping`);
      if (resp.ok) {
        return;
      }
    } catch {
      // Server still starting
    }
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(`Timed out waiting for bridge server at ${url}`);
}

test('TypeScript mobile client communicates end-to-end with live Rust bridge and real Antigravity', async () => {
  const exeName = process.platform === 'win32'
    ? 'antigravity-mobile-bridge.exe'
    : 'antigravity-mobile-bridge';
  const bridgeBin = path.join(repoRoot, 'bridge', 'target', 'debug', exeName);
  assert.ok(fs.existsSync(bridgeBin), `Expected compiled bridge binary at ${bridgeBin}`);

  const scratchRoot = path.join(repoRoot, '.scratch');
  fs.mkdirSync(scratchRoot, { recursive: true });
  const tempDataDir = fs.mkdtempSync(path.join(scratchRoot, 'e2e-'));
  const port = 19876;
  const token = 'e2e_test_bearer_token_987654321';
  const baseUrl = `http://127.0.0.1:${port}`;

  const child = spawn(bridgeBin, [], {
    env: {
      ...process.env,
      ANTIGRAVITY_MOBILE_HOST: '127.0.0.1',
      ANTIGRAVITY_MOBILE_PORT: String(port),
      ANTIGRAVITY_MOBILE_TOKEN: token,
      ANTIGRAVITY_MOBILE_DATA_DIR: tempDataDir,
      RUST_LOG: 'warn',
    },
    stdio: ['ignore', 'pipe', 'pipe'],
  });

  try {
    await waitForServer(baseUrl);

    const api = new BridgeApiClient({ baseUrl, token });
    const { health, latencyMs } = await api.measureHealth();
    assert.equal(health.service, 'antigravity-mobile-bridge');
    assert.equal(health.antigravity.connected, true);
    assert.ok(latencyMs >= 0);

    const convs = await api.listConversations({ pageSize: 5 });
    assert.ok(convs.conversations.length > 0, 'Expected real conversations from desktop Antigravity');

    const firstId = convs.conversations[0].id;
    const transcript = await api.getTranscript(firstId, { limit: 10 });
    assert.equal(transcript.conversationId, firstId);
    assert.ok(Array.isArray(transcript.messages));

    const registered = await api.registerIosDevice({
      udid: '00008130-E2E-TEST-DEVICE',
      name: 'iPhone 16 Pro E2E',
      autoResignEnabled: true,
    });
    assert.equal(registered.devices.length, 1);
    assert.equal(registered.devices[0].lifecycleState, 'valid');

    const refreshed = await api.markIosDeviceRefreshed('00008130-E2E-TEST-DEVICE');
    assert.equal(refreshed.devices[0].history.length, 1);
    assert.equal(refreshed.devices[0].history[0].success, true);

    const wsEvents = await new Promise<BridgeEvent[]>((resolve, reject) => {
      const received: BridgeEvent[] = [];
      const ws = new WebSocket(buildWebSocketUrl({ baseUrl, token }));
      const timer = setTimeout(() => {
        ws.close();
        reject(new Error(`Timed out waiting for initial WS events (got ${received.length})`));
      }, 8000);

      ws.onmessage = (ev) => {
        const parsed = JSON.parse(String(ev.data)) as BridgeEvent;
        received.push(parsed);
        if (received.length >= 2) {
          clearTimeout(timer);
          ws.close();
          resolve(received);
        }
      };
      ws.onerror = (err) => {
        clearTimeout(timer);
        reject(new Error(`WebSocket error: ${String(err)}`));
      };
    });

    const eventTypes = wsEvents.map((e) => e.type);
    assert.ok(eventTypes.includes('quota_updated'));
    assert.ok(eventTypes.includes('resign_status_updated'));
  } finally {
    child.kill();
    await new Promise((r) => setTimeout(r, 300));
    fs.rmSync(tempDataDir, { recursive: true, force: true });
  }
});
