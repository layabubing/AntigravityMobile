import React, { useState } from 'react';
import {
  ActivityIndicator,
  Alert,
  Linking,
  Modal,
  Pressable,
  RefreshControl,
  ScrollView,
  StyleSheet,
  Text,
  TextInput,
  View,
} from 'react-native';
import { Ionicons } from '@expo/vector-icons';
import { useRouter } from 'expo-router';

import { useBridge } from '../../src/context/BridgeContext';
import type { AccountQuotaSnapshot } from '../../src/types';
import {
  formatRelativeTime,
  formatResetCountdown,
  statusColor,
} from '../../src/utils/format';

export default function QuotasScreen() {
  const router = useRouter();
  const { client, credentials, accounts, wsConnected, refreshAll } = useBridge();

  const [refreshing, setRefreshing] = useState(false);
  const [modalVisible, setModalVisible] = useState(false);
  const [email, setEmail] = useState('');
  const [label, setLabel] = useState('');
  const [refreshToken, setRefreshToken] = useState('');
  const [oauthClientId, setOauthClientId] = useState('');
  const [oauthClientSecret, setOauthClientSecret] = useState('');
  const [submitting, setSubmitting] = useState(false);

  const handleRefresh = async () => {
    if (!client) {
      return;
    }
    setRefreshing(true);
    try {
      await client.refreshAllAccounts();
      await refreshAll();
    } catch (err) {
      Alert.alert('刷新失败', err instanceof Error ? err.message : String(err));
    } finally {
      setRefreshing(false);
    }
  };

  const handleImportAccount = async () => {
    if (!client) {
      return;
    }
    if (!refreshToken.trim()) {
      Alert.alert('参数缺失', '请输入 OAuth Refresh Token');
      return;
    }
    setSubmitting(true);
    try {
      await client.importAccount({
        email: email.trim() || undefined,
        label: label.trim() || undefined,
        refreshToken: refreshToken.trim(),
        oauthClientId: oauthClientId.trim() || undefined,
        oauthClientSecret: oauthClientSecret.trim() || undefined,
      });
      setModalVisible(false);
      setEmail('');
      setLabel('');
      setRefreshToken('');
      setOauthClientId('');
      setOauthClientSecret('');
      await refreshAll();
    } catch (err) {
      Alert.alert('导入失败', err instanceof Error ? err.message : String(err));
    } finally {
      setSubmitting(false);
    }
  };

  const handleStartOAuth = async () => {
    if (!client) {
      return;
    }
    setSubmitting(true);
    try {
      const res = await client.startOAuthFlow({
        label: label.trim() || undefined,
        oauthClientId: oauthClientId.trim() || undefined,
        oauthClientSecret: oauthClientSecret.trim() || undefined,
      });
      await Linking.openURL(res.authUrl);
      setModalVisible(false);
    } catch (err) {
      Alert.alert('启动授权失败', err instanceof Error ? err.message : String(err));
    } finally {
      setSubmitting(false);
    }
  };

  const handleDeleteAccount = (acc: AccountQuotaSnapshot) => {
    if (!client) {
      return;
    }
    Alert.alert('移除账号', `确认从电脑端加密存储中移除 ${acc.email}？`, [
      { text: '取消', style: 'cancel' },
      {
        text: '移除',
        style: 'destructive',
        onPress: async () => {
          try {
            await client.deleteAccount(acc.id);
            await refreshAll();
          } catch (err) {
            Alert.alert('移除失败', err instanceof Error ? err.message : String(err));
          }
        },
      },
    ]);
  };

  if (!credentials) {
    return (
      <View style={styles.emptyContainer}>
        <Ionicons name="link-outline" size={52} color="#3B82F6" />
        <Text style={styles.emptyTitle}>尚未连接电脑端桥接服务</Text>
        <Text style={styles.emptyDesc}>
          前往设置页扫描电脑端配对二维码，实时查看所有 Antigravity 账号剩余额度。
        </Text>
        <Pressable style={styles.primaryBtn} onPress={() => router.push('/(tabs)/settings')}>
          <Text style={styles.primaryBtnText}>前往连接配置</Text>
        </Pressable>
      </View>
    );
  }

  return (
    <View style={styles.container}>
      <View style={styles.topBar}>
        <View style={styles.statusPill}>
          <View
            style={[
              styles.dot,
              { backgroundColor: wsConnected ? '#22C55E' : '#F59E0B' },
            ]}
          />
          <Text style={styles.statusPillText}>
            {wsConnected ? `实时同步中 · ${accounts.length} 个账号` : '重新连接中...'}
          </Text>
        </View>
        <Pressable style={styles.addBtn} onPress={() => setModalVisible(true)}>
          <Ionicons name="add" size={18} color="#FFFFFF" />
          <Text style={styles.addBtnText}>添加账号</Text>
        </Pressable>
      </View>

      <ScrollView
        contentContainerStyle={styles.scrollContent}
        refreshControl={
          <RefreshControl
            refreshing={refreshing}
            onRefresh={handleRefresh}
            tintColor="#3B82F6"
          />
        }
      >
        {accounts.length === 0 ? (
          <View style={styles.card}>
            <Text style={styles.cardTitle}>暂无已绑定账号</Text>
            <Text style={styles.mutedText}>
              点击右上角“添加账号”，通过 Google OAuth 登录或导入 Refresh Token，即可实时监控所有账号各个模型的剩余额度与重置倒计时。
            </Text>
          </View>
        ) : (
          accounts.map((acc) => (
            <View key={acc.id} style={styles.card}>
              <View style={styles.cardHeader}>
                <View style={{ flex: 1 }}>
                  <View style={styles.titleRow}>
                    <Text style={styles.cardTitle}>{acc.label || acc.email}</Text>
                    <View
                      style={[
                        styles.badge,
                        { backgroundColor: `${statusColor(acc.status)}22` },
                      ]}
                    >
                      <Text style={[styles.badgeText, { color: statusColor(acc.status) }]}>
                        {acc.tier}
                      </Text>
                    </View>
                  </View>
                  <Text style={styles.subText}>
                    {acc.email}
                    {acc.lastCheckedAt ? ` · 更新于 ${formatRelativeTime(acc.lastCheckedAt)}` : ''}
                  </Text>
                </View>
                <Pressable onPress={() => handleDeleteAccount(acc)} style={styles.iconBtn}>
                  <Ionicons name="trash-outline" size={18} color="#94A3B8" />
                </Pressable>
              </View>

              {acc.lastError ? (
                <View style={styles.errorBox}>
                  <Text style={styles.errorText}>{acc.lastError}</Text>
                </View>
              ) : null}

              {acc.models.length === 0 && !acc.lastError ? (
                <Text style={styles.mutedText}>等待首次额度查询，下拉可立即刷新。</Text>
              ) : (
                acc.models.map((model) => {
                  const barColor = statusColor(model.status);
                  return (
                    <View key={model.modelId} style={styles.modelRow}>
                      <View style={styles.modelHeader}>
                        <Text style={styles.modelName}>{model.displayName}</Text>
                        <Text style={[styles.percentText, { color: barColor }]}>
                          {model.remainingPercent}%
                        </Text>
                      </View>
                      <View style={styles.progressTrack}>
                        <View
                          style={[
                            styles.progressFill,
                            {
                              width: `${model.remainingPercent}%`,
                              backgroundColor: barColor,
                            },
                          ]}
                        />
                      </View>
                      <Text style={styles.resetText}>
                        重置倒计时：{formatResetCountdown(model.resetTime)}
                      </Text>
                    </View>
                  );
                })
              )}
            </View>
          ))
        )}
      </ScrollView>

      <Modal visible={modalVisible} animationType="slide" transparent>
        <View style={styles.modalOverlay}>
          <View style={styles.modalCard}>
            <Text style={styles.modalTitle}>绑定 Antigravity 账号</Text>
            <TextInput
              style={styles.input}
              placeholder="备注名称（例如：主力账号）"
              placeholderTextColor="#64748B"
              value={label}
              onChangeText={setLabel}
            />
            <TextInput
              style={styles.input}
              placeholder="账号邮箱（导入令牌时选填）"
              placeholderTextColor="#64748B"
              autoCapitalize="none"
              value={email}
              onChangeText={setEmail}
            />
            <TextInput
              style={[styles.input, { minHeight: 72 }]}
              placeholder="OAuth Refresh Token（直接导入时必填）"
              placeholderTextColor="#64748B"
              multiline
              autoCapitalize="none"
              value={refreshToken}
              onChangeText={setRefreshToken}
            />
            <TextInput
              style={styles.input}
              placeholder="OAuth Client ID（若电脑端已配置可留空）"
              placeholderTextColor="#64748B"
              autoCapitalize="none"
              value={oauthClientId}
              onChangeText={setOauthClientId}
            />
            <TextInput
              style={styles.input}
              placeholder="OAuth Client Secret（选填）"
              placeholderTextColor="#64748B"
              autoCapitalize="none"
              secureTextEntry
              value={oauthClientSecret}
              onChangeText={setOauthClientSecret}
            />

            {submitting ? (
              <ActivityIndicator color="#3B82F6" style={{ marginVertical: 12 }} />
            ) : (
              <View style={styles.modalActions}>
                <Pressable style={styles.secondaryBtn} onPress={handleStartOAuth}>
                  <Text style={styles.secondaryBtnText}>OAuth 网页登录</Text>
                </Pressable>
                <Pressable style={styles.primaryBtn} onPress={handleImportAccount}>
                  <Text style={styles.primaryBtnText}>导入令牌</Text>
                </Pressable>
              </View>
            )}

            <Pressable style={styles.cancelLink} onPress={() => setModalVisible(false)}>
              <Text style={styles.cancelLinkText}>取消</Text>
            </Pressable>
          </View>
        </View>
      </Modal>
    </View>
  );
}

const styles = StyleSheet.create({
  container: { flex: 1, backgroundColor: '#0B1220' },
  topBar: {
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    paddingHorizontal: 16,
    paddingVertical: 12,
    borderBottomWidth: 1,
    borderBottomColor: '#1E293B',
  },
  statusPill: {
    flexDirection: 'row',
    alignItems: 'center',
    backgroundColor: '#111A2E',
    paddingHorizontal: 12,
    paddingVertical: 6,
    borderRadius: 999,
    gap: 8,
  },
  dot: { width: 8, height: 8, borderRadius: 4 },
  statusPillText: { color: '#CBD5E1', fontSize: 12, fontWeight: '600' },
  addBtn: {
    flexDirection: 'row',
    alignItems: 'center',
    backgroundColor: '#2563EB',
    paddingHorizontal: 12,
    paddingVertical: 7,
    borderRadius: 10,
    gap: 4,
  },
  addBtnText: { color: '#FFFFFF', fontSize: 13, fontWeight: '600' },
  scrollContent: { padding: 16, gap: 14 },
  card: {
    backgroundColor: '#111A2E',
    borderRadius: 16,
    borderWidth: 1,
    borderColor: '#1E293B',
    padding: 16,
    gap: 12,
  },
  cardHeader: { flexDirection: 'row', alignItems: 'flex-start', gap: 10 },
  titleRow: { flexDirection: 'row', alignItems: 'center', gap: 8, flexWrap: 'wrap' },
  cardTitle: { color: '#F8FAFC', fontSize: 16, fontWeight: '700' },
  subText: { color: '#94A3B8', fontSize: 12, marginTop: 3 },
  badge: { paddingHorizontal: 8, paddingVertical: 2, borderRadius: 6 },
  badgeText: { fontSize: 11, fontWeight: '700' },
  iconBtn: { padding: 4 },
  mutedText: { color: '#94A3B8', fontSize: 13, lineHeight: 20 },
  errorBox: {
    backgroundColor: '#7F1D1D44',
    borderColor: '#EF4444',
    borderWidth: 1,
    borderRadius: 10,
    padding: 10,
  },
  errorText: { color: '#FCA5A5', fontSize: 12 },
  modelRow: { gap: 6 },
  modelHeader: { flexDirection: 'row', justifyContent: 'space-between', alignItems: 'center' },
  modelName: { color: '#E2E8F0', fontSize: 13, fontWeight: '600' },
  percentText: { fontSize: 13, fontWeight: '700' },
  progressTrack: {
    height: 8,
    backgroundColor: '#1E293B',
    borderRadius: 4,
    overflow: 'hidden',
  },
  progressFill: { height: '100%', borderRadius: 4 },
  resetText: { color: '#64748B', fontSize: 11 },
  emptyContainer: {
    flex: 1,
    backgroundColor: '#0B1220',
    justifyContent: 'center',
    alignItems: 'center',
    padding: 28,
    gap: 14,
  },
  emptyTitle: { color: '#F8FAFC', fontSize: 18, fontWeight: '700' },
  emptyDesc: { color: '#94A3B8', fontSize: 14, textAlign: 'center', lineHeight: 21 },
  primaryBtn: {
    backgroundColor: '#2563EB',
    paddingHorizontal: 18,
    paddingVertical: 11,
    borderRadius: 12,
    alignItems: 'center',
    flex: 1,
  },
  primaryBtnText: { color: '#FFFFFF', fontSize: 14, fontWeight: '700' },
  secondaryBtn: {
    backgroundColor: '#1E293B',
    paddingHorizontal: 16,
    paddingVertical: 11,
    borderRadius: 12,
    alignItems: 'center',
    flex: 1,
  },
  secondaryBtnText: { color: '#E2E8F0', fontSize: 14, fontWeight: '600' },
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
    borderTopWidth: 1,
    borderColor: '#1E293B',
  },
  modalTitle: { color: '#F8FAFC', fontSize: 17, fontWeight: '700', marginBottom: 4 },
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
  modalActions: { flexDirection: 'row', gap: 10, marginTop: 4 },
  cancelLink: { alignItems: 'center', paddingVertical: 8 },
  cancelLinkText: { color: '#94A3B8', fontSize: 14 },
});
