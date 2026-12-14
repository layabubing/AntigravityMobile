import React, { useState } from 'react';
import {
  ActivityIndicator,
  Alert,
  Linking,
  Modal,
  Platform,
  Pressable,
  ScrollView,
  StyleSheet,
  Text,
  TextInput,
  View,
} from 'react-native';
import { CameraView, useCameraPermissions } from 'expo-camera';
import { Ionicons } from '@expo/vector-icons';

import { parsePairingUri } from '../../src/api';
import { useBridge } from '../../src/context/BridgeContext';
import {
  computeSevenDayProgress,
  formatSevenDayRemaining,
  statusColor,
} from '../../src/utils/format';

export default function SettingsScreen() {
  const {
    credentials,
    client,
    wsConnected,
    health,
    latencyMs,
    resignOverview,
    connect,
    disconnect,
    refreshResignOverview,
  } = useBridge();

  const [baseUrl, setBaseUrl] = useState(credentials?.baseUrl ?? '');
  const [token, setToken] = useState(credentials?.token ?? '');
  const [connecting, setConnecting] = useState(false);

  const [scannerVisible, setScannerVisible] = useState(false);
  const [permission, requestPermission] = useCameraPermissions();

  const [deviceModalVisible, setDeviceModalVisible] = useState(false);
  const [deviceUdid, setDeviceUdid] = useState('');
  const [deviceName, setDeviceName] = useState(Platform.OS === 'ios' ? '我的 iPhone' : 'iPhone');
  const [busyAction, setBusyAction] = useState(false);

  const handleManualConnect = async () => {
    if (!baseUrl.trim() || !token.trim()) {
      Alert.alert('参数不完整', '请填写电脑端服务地址与访问令牌。');
      return;
    }
    setConnecting(true);
    try {
      await connect({ baseUrl: baseUrl.trim(), token: token.trim() });
      Alert.alert('连接成功', '已连接到电脑端 AntigravityMobile 桥接服务。');
    } catch (err) {
      Alert.alert('连接失败', err instanceof Error ? err.message : String(err));
    } finally {
      setConnecting(false);
    }
  };

  const handleOpenScanner = async () => {
    if (!permission?.granted) {
      const res = await requestPermission();
      if (!res.granted) {
        Alert.alert('需要相机权限', '请在系统设置中允许相机权限后再扫描配对二维码。');
        return;
      }
    }
    setScannerVisible(true);
  };

  const handleBarcodeScanned = async ({ data }: { data: string }) => {
    setScannerVisible(false);
    try {
      const creds = parsePairingUri(data);
      setBaseUrl(creds.baseUrl);
      setToken(creds.token);
      setConnecting(true);
      await connect(creds);
      Alert.alert('配对成功', `已绑定电脑端服务：${creds.baseUrl}`);
    } catch (err) {
      Alert.alert('配对失败', err instanceof Error ? err.message : String(err));
    } finally {
      setConnecting(false);
    }
  };

  const handleRegisterDevice = async () => {
    if (!client) {
      return;
    }
    if (!deviceUdid.trim() || !deviceName.trim()) {
      Alert.alert('参数不完整', '请输入设备名称与 iOS UDID。');
      return;
    }
    setBusyAction(true);
    try {
      await client.registerIosDevice({
        udid: deviceUdid.trim(),
        name: deviceName.trim(),
        autoResignEnabled: true,
      });
      setDeviceModalVisible(false);
      setDeviceUdid('');
      await refreshResignOverview();
    } catch (err) {
      Alert.alert('登记设备失败', err instanceof Error ? err.message : String(err));
    } finally {
      setBusyAction(false);
    }
  };

  const handleOpenSideStoreUrl = async (url: string, fallbackHint: string) => {
    try {
      const supported = await Linking.canOpenURL(url);
      if (!supported) {
        Alert.alert('未检测到 SideStore', `${fallbackHint}\n地址：${url}`);
        return;
      }
      await Linking.openURL(url);
    } catch (err) {
      Alert.alert('打开失败', err instanceof Error ? err.message : String(err));
    }
  };

  const handleTriggerPcResign = async (udid: string) => {
    if (!client) {
      return;
    }
    setBusyAction(true);
    try {
      await client.triggerIosResign(udid);
      await refreshResignOverview();
      Alert.alert('重新签名完成', '电脑端已执行重新签名并更新七天到期时间。');
    } catch (err) {
      Alert.alert('电脑端重新签名失败', err instanceof Error ? err.message : String(err));
    } finally {
      setBusyAction(false);
    }
  };

  const handleMarkRefreshed = async (udid: string) => {
    if (!client) {
      return;
    }
    setBusyAction(true);
    try {
      await client.markIosDeviceRefreshed(udid);
      await refreshResignOverview();
      Alert.alert('已同步续签计时', '七天证书有效期已重置为完整七天，并更新到期提醒。');
    } catch (err) {
      Alert.alert('同步失败', err instanceof Error ? err.message : String(err));
    } finally {
      setBusyAction(false);
    }
  };

  return (
    <ScrollView style={styles.container} contentContainerStyle={styles.content}>
      <View style={styles.card}>
        <View style={styles.cardTitleRow}>
          <Ionicons name="desktop-outline" size={20} color="#3B82F6" />
          <Text style={styles.cardTitle}>电脑端桥接连接</Text>
        </View>

        {credentials ? (
          <View style={styles.connectedBox}>
            <View style={styles.statusRow}>
              <View
                style={[
                  styles.dot,
                  { backgroundColor: wsConnected ? '#22C55E' : '#F59E0B' },
                ]}
              />
              <Text style={styles.statusLabel}>
                {wsConnected ? '已建立实时连接' : '连接恢复中'}
                {latencyMs !== null ? ` · ${latencyMs}ms` : ''}
              </Text>
            </View>
            <Text style={styles.metaLine}>桥接地址：{credentials.baseUrl}</Text>
            <Text style={styles.metaLine}>
              电脑 Antigravity：
              {health?.antigravity.connected
                ? `在线 (${health.antigravity.lsVersion ?? 'active'})`
                : '离线'}
            </Text>
            <Pressable style={styles.dangerBtn} onPress={disconnect}>
              <Text style={styles.dangerBtnText}>断开当前电脑绑定</Text>
            </Pressable>
          </View>
        ) : null}

        <Pressable style={styles.scanBtn} onPress={handleOpenScanner}>
          <Ionicons name="qr-code-outline" size={18} color="#FFFFFF" />
          <Text style={styles.scanBtnText}>扫描电脑端配对二维码</Text>
        </Pressable>

        <TextInput
          style={styles.input}
          placeholder="桥接服务地址（例如 http://192.168.1.10:18790）"
          placeholderTextColor="#64748B"
          autoCapitalize="none"
          value={baseUrl}
          onChangeText={setBaseUrl}
        />
        <TextInput
          style={styles.input}
          placeholder="访问令牌（Bearer Token）"
          placeholderTextColor="#64748B"
          autoCapitalize="none"
          value={token}
          onChangeText={setToken}
        />

        <Pressable
          style={[styles.primaryBtn, connecting && { opacity: 0.6 }]}
          disabled={connecting}
          onPress={handleManualConnect}
        >
          {connecting ? (
            <ActivityIndicator color="#FFFFFF" />
          ) : (
            <Text style={styles.primaryBtnText}>保存并测试连接</Text>
          )}
        </Pressable>
      </View>

      <View style={styles.card}>
        <View style={styles.cardTitleRow}>
          <Ionicons name="shield-checkmark-outline" size={20} color="#22C55E" />
          <Text style={styles.cardTitle}>iOS 七天自动续签中心</Text>
        </View>

        {!resignOverview ? (
          <Text style={styles.mutedText}>连接电脑端桥接服务后可查看并管理 iOS 七天续签状态。</Text>
        ) : (
          <>
            <Text style={styles.metaLine}>
              AltSource 订阅地址：{resignOverview.sourceUrl}
            </Text>
            <Text style={styles.metaLine}>
              本地 IPA 安装包：{resignOverview.ipaAvailable ? '已就绪' : '尚未放入电脑 data 目录'}
              {' · '}提前续签阈值：{resignOverview.resignBeforeHours} 小时
            </Text>

            <View style={styles.btnRow}>
              <Pressable
                style={styles.secondaryBtn}
                onPress={() =>
                  handleOpenSideStoreUrl(
                    resignOverview.sidestoreAddUrl,
                    '请先在 iPhone 上安装 SideStore，再添加此源。',
                  )
                }
              >
                <Text style={styles.secondaryBtnText}>添加到 SideStore</Text>
              </Pressable>
              <Pressable
                style={styles.primaryBtn}
                onPress={() =>
                  handleOpenSideStoreUrl(
                    resignOverview.sidestoreRefreshUrl,
                    '请先安装 SideStore 并开启 LocalDevVPN 后执行刷新。',
                  )
                }
              >
                <Text style={styles.primaryBtnText}>一键唤起续签</Text>
              </Pressable>
            </View>

            <Pressable
              style={styles.outlineBtn}
              onPress={() => setDeviceModalVisible(true)}
            >
              <Ionicons name="phone-portrait-outline" size={16} color="#93C5FD" />
              <Text style={styles.outlineBtnText}>登记 iPhone 设备跟踪七天倒计时</Text>
            </Pressable>

            {resignOverview.devices.map((dev) => {
              const color = statusColor(dev.lifecycleState);
              const pct = Math.round(computeSevenDayProgress(dev.remainingSeconds) * 100);
              return (
                <View key={dev.udid} style={styles.deviceBox}>
                  <View style={styles.deviceHeader}>
                    <Text style={styles.deviceName}>{dev.name}</Text>
                    <Text style={[styles.deviceStatus, { color }]}>
                      {formatSevenDayRemaining(dev.remainingSeconds)}
                    </Text>
                  </View>
                  <View style={styles.progressTrack}>
                    <View
                      style={[
                        styles.progressFill,
                        { width: `${pct}%`, backgroundColor: color },
                      ]}
                    />
                  </View>
                  <Text style={styles.metaLine}>UDID：{dev.udid}</Text>
                  {dev.lastError ? (
                    <Text style={styles.errLine}>最近异常：{dev.lastError}</Text>
                  ) : null}

                  <View style={styles.btnRow}>
                    <Pressable
                      style={styles.secondaryBtn}
                      disabled={busyAction}
                      onPress={() => handleMarkRefreshed(dev.udid)}
                    >
                      <Text style={styles.secondaryBtnText}>已用 SideStore 刷新</Text>
                    </Pressable>
                    <Pressable
                      style={styles.primaryBtn}
                      disabled={busyAction}
                      onPress={() => handleTriggerPcResign(dev.udid)}
                    >
                      <Text style={styles.primaryBtnText}>电脑立即重签</Text>
                    </Pressable>
                  </View>
                </View>
              );
            })}

            <View style={styles.guideBox}>
              <Text style={styles.guideTitle}>零电脑自动续签（iOS 快捷指令配置）</Text>
              <Text style={styles.guideStep}>1. 在 SideStore 添加上方订阅源并安装 AntigravityMobile。</Text>
              <Text style={styles.guideStep}>2. 打开 iOS「快捷指令」→「自动化」→ 新建每日定时触发（关闭运行前询问）。</Text>
              <Text style={styles.guideStep}>3. 依次添加动作：连接 LocalDevVPN → 等待 2 秒 → SideStore「Refresh All Apps」→ 等待 30 秒 → 断开 VPN。</Text>
              <Text style={styles.guideStep}>4. 电脑端桥接服务同时会在证书满第五天自动触发 sideloader-cli 兜底续签。</Text>
            </View>
          </>
        )}
      </View>

      <Modal visible={scannerVisible} animationType="slide">
        <View style={styles.scannerRoot}>
          <CameraView
            style={StyleSheet.absoluteFillObject}
            barcodeScannerSettings={{ barcodeTypes: ['qr'] }}
            onBarcodeScanned={handleBarcodeScanned}
          />
          <View style={styles.scannerOverlay}>
            <Text style={styles.scannerHint}>对准电脑端 /pair 页面二维码</Text>
            <Pressable
              style={styles.dangerBtn}
              onPress={() => setScannerVisible(false)}
            >
              <Text style={styles.dangerBtnText}>关闭扫描</Text>
            </Pressable>
          </View>
        </View>
      </Modal>

      <Modal visible={deviceModalVisible} animationType="slide" transparent>
        <View style={styles.modalOverlay}>
          <View style={styles.modalCard}>
            <Text style={styles.cardTitle}>登记 iOS 设备</Text>
            <TextInput
              style={styles.input}
              placeholder="设备名称（例如：iPhone 16 Pro）"
              placeholderTextColor="#64748B"
              value={deviceName}
              onChangeText={setDeviceName}
            />
            <TextInput
              style={styles.input}
              placeholder="设备 UDID（可在 iTunes / sideloader-cli 中查看）"
              placeholderTextColor="#64748B"
              autoCapitalize="none"
              value={deviceUdid}
              onChangeText={setDeviceUdid}
            />
            <View style={styles.btnRow}>
              <Pressable
                style={styles.secondaryBtn}
                onPress={() => setDeviceModalVisible(false)}
              >
                <Text style={styles.secondaryBtnText}>取消</Text>
              </Pressable>
              <Pressable
                style={styles.primaryBtn}
                disabled={busyAction}
                onPress={handleRegisterDevice}
              >
                <Text style={styles.primaryBtnText}>保存设备</Text>
              </Pressable>
            </View>
          </View>
        </View>
      </Modal>
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  container: { flex: 1, backgroundColor: '#0B1220' },
  content: { padding: 16, gap: 16, paddingBottom: 32 },
  card: {
    backgroundColor: '#111A2E',
    borderRadius: 16,
    borderWidth: 1,
    borderColor: '#1E293B',
    padding: 16,
    gap: 12,
  },
  cardTitleRow: { flexDirection: 'row', alignItems: 'center', gap: 8 },
  cardTitle: { color: '#F8FAFC', fontSize: 16, fontWeight: '700' },
  connectedBox: {
    backgroundColor: '#0B1220',
    borderRadius: 12,
    padding: 12,
    gap: 6,
    borderWidth: 1,
    borderColor: '#1E293B',
  },
  statusRow: { flexDirection: 'row', alignItems: 'center', gap: 8 },
  dot: { width: 8, height: 8, borderRadius: 4 },
  statusLabel: { color: '#E2E8F0', fontSize: 13, fontWeight: '700' },
  metaLine: { color: '#94A3B8', fontSize: 12, lineHeight: 18 },
  errLine: { color: '#FCA5A5', fontSize: 12 },
  mutedText: { color: '#94A3B8', fontSize: 13 },
  scanBtn: {
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'center',
    gap: 8,
    backgroundColor: '#0EA5E9',
    paddingVertical: 11,
    borderRadius: 12,
  },
  scanBtnText: { color: '#FFFFFF', fontSize: 14, fontWeight: '700' },
  input: {
    backgroundColor: '#0B1220',
    borderWidth: 1,
    borderColor: '#334155',
    borderRadius: 12,
    paddingHorizontal: 14,
    paddingVertical: 10,
    color: '#F8FAFC',
    fontSize: 14,
  },
  btnRow: { flexDirection: 'row', gap: 10 },
  primaryBtn: {
    backgroundColor: '#2563EB',
    paddingVertical: 11,
    paddingHorizontal: 14,
    borderRadius: 12,
    alignItems: 'center',
    flex: 1,
  },
  primaryBtnText: { color: '#FFFFFF', fontSize: 13, fontWeight: '700' },
  secondaryBtn: {
    backgroundColor: '#1E293B',
    paddingVertical: 11,
    paddingHorizontal: 14,
    borderRadius: 12,
    alignItems: 'center',
    flex: 1,
  },
  secondaryBtnText: { color: '#E2E8F0', fontSize: 13, fontWeight: '600' },
  outlineBtn: {
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'center',
    gap: 8,
    borderWidth: 1,
    borderColor: '#334155',
    borderRadius: 12,
    paddingVertical: 10,
  },
  outlineBtnText: { color: '#93C5FD', fontSize: 13, fontWeight: '600' },
  dangerBtn: {
    backgroundColor: '#7F1D1D',
    paddingVertical: 9,
    paddingHorizontal: 14,
    borderRadius: 10,
    alignItems: 'center',
    marginTop: 4,
  },
  dangerBtnText: { color: '#FECACA', fontSize: 13, fontWeight: '700' },
  deviceBox: {
    backgroundColor: '#0B1220',
    borderRadius: 12,
    borderWidth: 1,
    borderColor: '#1E293B',
    padding: 12,
    gap: 8,
  },
  deviceHeader: {
    flexDirection: 'row',
    justifyContent: 'space-between',
    alignItems: 'center',
  },
  deviceName: { color: '#F8FAFC', fontSize: 14, fontWeight: '700' },
  deviceStatus: { fontSize: 12, fontWeight: '700' },
  progressTrack: {
    height: 8,
    backgroundColor: '#1E293B',
    borderRadius: 4,
    overflow: 'hidden',
  },
  progressFill: { height: '100%', borderRadius: 4 },
  guideBox: {
    backgroundColor: '#0B1220',
    borderRadius: 12,
    padding: 12,
    gap: 6,
    borderWidth: 1,
    borderColor: '#1E293B',
  },
  guideTitle: { color: '#93C5FD', fontSize: 13, fontWeight: '700', marginBottom: 2 },
  guideStep: { color: '#CBD5E1', fontSize: 12, lineHeight: 18 },
  scannerRoot: { flex: 1, backgroundColor: '#000000', justifyContent: 'flex-end' },
  scannerOverlay: {
    backgroundColor: 'rgba(11,18,32,0.88)',
    padding: 24,
    gap: 14,
    alignItems: 'center',
  },
  scannerHint: { color: '#F8FAFC', fontSize: 15, fontWeight: '600' },
  modalOverlay: {
    flex: 1,
    backgroundColor: 'rgba(0,0,0,0.65)',
    justifyContent: 'flex-end',
  },
  modalCard: {
    backgroundColor: '#111A2E',
    borderTopLeftRadius: 22,
    borderTopRightRadius: 22,
    padding: 20,
    gap: 12,
  },
});
