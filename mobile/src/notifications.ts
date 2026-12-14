import { Platform } from 'react-native';
import * as Notifications from 'expo-notifications';

import type { IosDeviceStatusView } from './types';

Notifications.setNotificationHandler({
  handleNotification: async () => ({
    shouldShowBanner: true,
    shouldShowList: true,
    shouldPlaySound: true,
    shouldSetBadge: false,
  }),
});

export async function requestNotificationPermission(): Promise<boolean> {
  if (Platform.OS === 'web') {
    return false;
  }
  const current = await Notifications.getPermissionsAsync();
  if (current.status === 'granted') {
    return true;
  }
  const next = await Notifications.requestPermissionsAsync();
  return next.status === 'granted';
}

export async function notifyTaskCompleted(title: string): Promise<void> {
  if (Platform.OS === 'web') {
    return;
  }
  await Notifications.scheduleNotificationAsync({
    content: {
      title: 'Antigravity 任务已完成',
      body: title,
    },
    trigger: null,
  });
}

export async function scheduleSevenDayExpiryReminders(
  device: IosDeviceStatusView,
): Promise<void> {
  if (Platform.OS !== 'ios') {
    return;
  }
  const granted = await requestNotificationPermission();
  if (!granted) {
    return;
  }

  await Notifications.cancelAllScheduledNotificationsAsync();

  const expiresMs = Date.parse(device.expiresAt);
  if (Number.isNaN(expiresMs)) {
    return;
  }

  const dayFiveTriggerMs = expiresMs - 48 * 3600 * 1000;
  const daySixTriggerMs = expiresMs - 12 * 3600 * 1000;
  const now = Date.now();

  if (dayFiveTriggerMs > now) {
    await Notifications.scheduleNotificationAsync({
      content: {
        title: 'iOS 签名进入自动续签窗口',
        body: `${device.name} 剩余不足两天，请确认 SideStore 或电脑端桥接服务完成自动续签。`,
      },
      trigger: {
        type: Notifications.SchedulableTriggerInputTypes.DATE,
        date: new Date(dayFiveTriggerMs),
      },
    });
  }

  if (daySixTriggerMs > now) {
    await Notifications.scheduleNotificationAsync({
      content: {
        title: 'iOS 签名即将到期',
        body: `${device.name} 距离七天证书到期不足十二小时，请立即打开 SideStore 刷新应用。`,
      },
      trigger: {
        type: Notifications.SchedulableTriggerInputTypes.DATE,
        date: new Date(daySixTriggerMs),
      },
    });
  }
}
