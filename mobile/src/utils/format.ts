export function formatResetCountdown(resetIso: string | null, nowMs = Date.now()): string {
  if (!resetIso) {
    return '未提供重置时间';
  }
  const target = Date.parse(resetIso);
  if (Number.isNaN(target)) {
    return '重置时间格式无效';
  }
  const diffSec = Math.floor((target - nowMs) / 1000);
  if (diffSec <= 0) {
    return '即将重置';
  }
  const days = Math.floor(diffSec / 86400);
  const hours = Math.floor((diffSec % 86400) / 3600);
  const mins = Math.floor((diffSec % 3600) / 60);
  if (days > 0) {
    return `${days}天 ${hours}小时`;
  }
  if (hours > 0) {
    return `${hours}小时 ${mins}分钟`;
  }
  return `${Math.max(1, mins)}分钟`;
}

export function formatSevenDayRemaining(remainingSeconds: number): string {
  if (remainingSeconds <= 0) {
    return '已过期，需要重新签名';
  }
  const days = Math.floor(remainingSeconds / 86400);
  const hours = Math.floor((remainingSeconds % 86400) / 3600);
  const mins = Math.floor((remainingSeconds % 3600) / 60);
  if (days > 0) {
    return `剩余 ${days}天 ${hours}小时`;
  }
  if (hours > 0) {
    return `剩余 ${hours}小时 ${mins}分钟`;
  }
  return `剩余 ${Math.max(1, mins)}分钟`;
}

export function computeSevenDayProgress(remainingSeconds: number): number {
  const total = 7 * 86400;
  return Math.max(0, Math.min(1, remainingSeconds / total));
}

export function formatRelativeTime(iso: string | undefined | null, nowMs = Date.now()): string {
  if (!iso) {
    return '';
  }
  const ts = Date.parse(iso);
  if (Number.isNaN(ts)) {
    return '';
  }
  const diffSec = Math.max(0, Math.floor((nowMs - ts) / 1000));
  if (diffSec < 60) {
    return '刚刚';
  }
  if (diffSec < 3600) {
    return `${Math.floor(diffSec / 60)}分钟前`;
  }
  if (diffSec < 86400) {
    return `${Math.floor(diffSec / 3600)}小时前`;
  }
  return `${Math.floor(diffSec / 86400)}天前`;
}

export function statusColor(status: string): string {
  switch (status) {
    case 'healthy':
    case 'valid':
    case 'RUN_STATE_IDLE':
      return '#22C55E';
    case 'warning':
    case 'expiring_soon':
    case 'RUN_STATE_RUNNING':
      return '#F59E0B';
    case 'rate_limited':
    case 'expired':
    case 'error':
      return '#EF4444';
    default:
      return '#64748B';
  }
}

export function runStateLabel(runState?: string): string {
  switch (runState) {
    case 'RUN_STATE_RUNNING':
      return '运行中';
    case 'RUN_STATE_CANCELLING':
      return '正在停止';
    case 'RUN_STATE_IDLE':
      return '空闲';
    default:
      return '未知状态';
  }
}
