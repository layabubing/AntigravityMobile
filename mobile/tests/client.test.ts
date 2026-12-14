import test from 'node:test';
import assert from 'node:assert/strict';

import {
  buildWebSocketUrl,
  normalizeBaseUrl,
  parsePairingUri,
} from '../src/api.ts';
import {
  computeSevenDayProgress,
  formatResetCountdown,
  formatSevenDayRemaining,
  runStateLabel,
  statusColor,
} from '../src/utils/format.ts';

test('parsePairingUri parses valid bridge QR URI and rejects invalid protocol', () => {
  const creds = parsePairingUri(
    'antigravitymobile://pair?url=http%3A%2F%2F192.168.1.50%3A18790&token=secret_tok_123',
  );
  assert.equal(creds.baseUrl, 'http://192.168.1.50:18790');
  assert.equal(creds.token, 'secret_tok_123');

  assert.throws(
    () => parsePairingUri('https://example.com/?url=a&token=b'),
    /Unsupported pairing protocol/,
  );
});

test('normalizeBaseUrl and buildWebSocketUrl build valid HTTP/WS endpoints', () => {
  assert.equal(normalizeBaseUrl('192.168.1.8:18790/'), 'http://192.168.1.8:18790');
  assert.equal(
    buildWebSocketUrl({ baseUrl: 'https://bridge.example.com/', token: 'tok+1' }),
    'wss://bridge.example.com/ws?token=tok%2B1',
  );
});

test('countdown and seven-day signing formatters calculate exact labels and progress', () => {
  const baseMs = Date.parse('2026-12-14T12:00:00Z');
  assert.equal(
    formatResetCountdown('2026-12-14T15:30:00Z', baseMs),
    '3小时 30分钟',
  );
  assert.equal(
    formatResetCountdown('2026-12-16T14:00:00Z', baseMs),
    '2天 2小时',
  );
  assert.equal(formatSevenDayRemaining(5 * 86400 + 3 * 3600), '剩余 5天 3小时');
  assert.equal(formatSevenDayRemaining(0), '已过期，需要重新签名');
  assert.equal(computeSevenDayProgress(7 * 86400), 1);
  assert.equal(computeSevenDayProgress(3.5 * 86400), 0.5);
  assert.equal(runStateLabel('RUN_STATE_RUNNING'), '运行中');
  assert.equal(statusColor('rate_limited'), '#EF4444');
});
