import React, { useMemo, useState } from 'react';
import {
  ActivityIndicator,
  Alert,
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
import type { Conversation } from '../../src/types';
import {
  formatRelativeTime,
  runStateLabel,
  statusColor,
} from '../../src/utils/format';

const MODEL_OPTIONS = [
  { id: 'pro', label: 'Pro' },
  { id: 'flash', label: 'Flash' },
  { id: 'flash_lite', label: 'Flash Lite' },
];

export default function SessionsScreen() {
  const router = useRouter();
  const { client, credentials, conversations, health, refreshConversations } = useBridge();

  const [refreshing, setRefreshing] = useState(false);
  const [search, setSearch] = useState('');
  const [onlyRunning, setOnlyRunning] = useState(false);
  const [createVisible, setCreateVisible] = useState(false);
  const [newTitle, setNewTitle] = useState('');
  const [newPrompt, setNewPrompt] = useState('');
  const [newModel, setNewModel] = useState('pro');
  const [creating, setCreating] = useState(false);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return conversations.filter((c) => {
      if (onlyRunning && c.state.runState !== 'RUN_STATE_RUNNING') {
        return false;
      }
      if (!q) {
        return true;
      }
      const title = (c.annotations.title ?? '').toLowerCase();
      const summary = (c.state.summary ?? '').toLowerCase();
      return title.includes(q) || summary.includes(q) || c.id.toLowerCase().includes(q);
    });
  }, [conversations, search, onlyRunning]);

  const handleRefresh = async () => {
    setRefreshing(true);
    try {
      await refreshConversations();
    } catch (err) {
      Alert.alert('刷新会话失败', err instanceof Error ? err.message : String(err));
    } finally {
      setRefreshing(false);
    }
  };

  const handleCreateTask = async () => {
    if (!client) {
      return;
    }
    if (!newPrompt.trim()) {
      Alert.alert('请输入任务内容', '发送给电脑端 Antigravity 的任务指令不能为空。');
      return;
    }
    setCreating(true);
    try {
      const created = await client.createConversation({
        title: newTitle.trim() || undefined,
        model: newModel,
        prompt: newPrompt.trim(),
        tags: ['mobile'],
      });
      setCreateVisible(false);
      setNewTitle('');
      setNewPrompt('');
      await refreshConversations();
      router.push(`/session/${created.id}`);
    } catch (err) {
      Alert.alert('新建任务失败', err instanceof Error ? err.message : String(err));
    } finally {
      setCreating(false);
    }
  };

  const handleArchive = (conv: Conversation) => {
    if (!client) {
      return;
    }
    Alert.alert('归档会话', `确认归档「${conv.annotations.title || conv.id}」？`, [
      { text: '取消', style: 'cancel' },
      {
        text: '归档',
        onPress: async () => {
          try {
            await client.updateConversation(conv.id, { archived: true });
            await refreshConversations();
          } catch (err) {
            Alert.alert('操作失败', err instanceof Error ? err.message : String(err));
          }
        },
      },
    ]);
  };

  if (!credentials) {
    return (
      <View style={styles.emptyContainer}>
        <Ionicons name="desktop-outline" size={52} color="#3B82F6" />
        <Text style={styles.emptyTitle}>未绑定电脑端 Antigravity</Text>
        <Text style={styles.emptyDesc}>
          连接电脑端桥接服务后，可直接浏览电脑上的全部 Antigravity 会话并远程发送新任务。
        </Text>
        <Pressable style={styles.primaryBtn} onPress={() => router.push('/(tabs)/settings')}>
          <Text style={styles.primaryBtnText}>前往连接配置</Text>
        </Pressable>
      </View>
    );
  }

  return (
    <View style={styles.container}>
      <View style={styles.toolbar}>
        <TextInput
          style={styles.searchInput}
          placeholder="搜索会话标题或内容..."
          placeholderTextColor="#64748B"
          value={search}
          onChangeText={setSearch}
        />
        <Pressable
          style={[styles.filterBtn, onlyRunning && styles.filterBtnActive]}
          onPress={() => setOnlyRunning((v) => !v)}
        >
          <Text style={[styles.filterBtnText, onlyRunning && { color: '#FFFFFF' }]}>
            运行中
          </Text>
        </Pressable>
        <Pressable style={styles.newTaskBtn} onPress={() => setCreateVisible(true)}>
          <Ionicons name="add" size={20} color="#FFFFFF" />
        </Pressable>
      </View>

      {health && !health.antigravity.connected ? (
        <View style={styles.warnBanner}>
          <Text style={styles.warnText}>
            电脑端 Antigravity 客户端未连接：{health.antigravity.error ?? '请确认电脑端已启动 Antigravity'}
          </Text>
        </View>
      ) : null}

      <ScrollView
        contentContainerStyle={styles.listContent}
        refreshControl={
          <RefreshControl
            refreshing={refreshing}
            onRefresh={handleRefresh}
            tintColor="#3B82F6"
          />
        }
      >
        {filtered.length === 0 ? (
          <View style={styles.card}>
            <Text style={styles.mutedText}>暂无匹配的会话记录，点击右上角加号可向电脑下发新任务。</Text>
          </View>
        ) : (
          filtered.map((conv) => {
            const title = conv.annotations.title || conv.state.summary || conv.id;
            const runState = conv.state.runState ?? 'RUN_STATE_IDLE';
            const color = statusColor(runState);
            return (
              <Pressable
                key={conv.id}
                style={styles.card}
                onPress={() => router.push(`/session/${conv.id}`)}
                onLongPress={() => handleArchive(conv)}
              >
                <View style={styles.rowBetween}>
                  <View style={styles.stateChip}>
                    <View style={[styles.stateDot, { backgroundColor: color }]} />
                    <Text style={[styles.stateText, { color }]}>{runStateLabel(runState)}</Text>
                  </View>
                  <Text style={styles.timeText}>
                    {formatRelativeTime(conv.state.updateTime || conv.metadata?.createTime)}
                  </Text>
                </View>

                <Text style={styles.titleText} numberOfLines={2}>
                  {title}
                </Text>

                {conv.state.summary && conv.annotations.title ? (
                  <Text style={styles.summaryText} numberOfLines={2}>
                    {conv.state.summary}
                  </Text>
                ) : null}
              </Pressable>
            );
          })
        )}
      </ScrollView>

      <Modal visible={createVisible} animationType="slide" transparent>
        <View style={styles.modalOverlay}>
          <View style={styles.modalCard}>
            <Text style={styles.modalTitle}>新建电脑端 Antigravity 任务</Text>
            <TextInput
              style={styles.input}
              placeholder="会话标题（选填，留空自动生成）"
              placeholderTextColor="#64748B"
              value={newTitle}
              onChangeText={setNewTitle}
            />
            <View style={styles.modelRow}>
              {MODEL_OPTIONS.map((m) => (
                <Pressable
                  key={m.id}
                  style={[styles.modelChip, newModel === m.id && styles.modelChipActive]}
                  onPress={() => setNewModel(m.id)}
                >
                  <Text
                    style={[
                      styles.modelChipText,
                      newModel === m.id && { color: '#FFFFFF' },
                    ]}
                  >
                    {m.label}
                  </Text>
                </Pressable>
              ))}
            </View>
            <TextInput
              style={[styles.input, { minHeight: 110, textAlignVertical: 'top' }]}
              placeholder="输入要让电脑端 Antigravity 执行的任务..."
              placeholderTextColor="#64748B"
              multiline
              value={newPrompt}
              onChangeText={setNewPrompt}
            />

            {creating ? (
              <ActivityIndicator color="#3B82F6" style={{ marginVertical: 12 }} />
            ) : (
              <View style={styles.modalActions}>
                <Pressable
                  style={styles.secondaryBtn}
                  onPress={() => setCreateVisible(false)}
                >
                  <Text style={styles.secondaryBtnText}>取消</Text>
                </Pressable>
                <Pressable style={styles.primaryBtn} onPress={handleCreateTask}>
                  <Text style={styles.primaryBtnText}>立即下发</Text>
                </Pressable>
              </View>
            )}
          </View>
        </View>
      </Modal>
    </View>
  );
}

const styles = StyleSheet.create({
  container: { flex: 1, backgroundColor: '#0B1220' },
  toolbar: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 8,
    paddingHorizontal: 16,
    paddingVertical: 12,
    borderBottomWidth: 1,
    borderBottomColor: '#1E293B',
  },
  searchInput: {
    flex: 1,
    backgroundColor: '#111A2E',
    borderWidth: 1,
    borderColor: '#1E293B',
    borderRadius: 10,
    paddingHorizontal: 12,
    paddingVertical: 8,
    color: '#F8FAFC',
    fontSize: 14,
  },
  filterBtn: {
    paddingHorizontal: 10,
    paddingVertical: 8,
    borderRadius: 10,
    backgroundColor: '#111A2E',
    borderWidth: 1,
    borderColor: '#1E293B',
  },
  filterBtnActive: { backgroundColor: '#D97706', borderColor: '#D97706' },
  filterBtnText: { color: '#94A3B8', fontSize: 12, fontWeight: '600' },
  newTaskBtn: {
    width: 36,
    height: 36,
    borderRadius: 10,
    backgroundColor: '#2563EB',
    alignItems: 'center',
    justifyContent: 'center',
  },
  warnBanner: {
    backgroundColor: '#7F1D1D55',
    paddingHorizontal: 16,
    paddingVertical: 10,
    borderBottomWidth: 1,
    borderBottomColor: '#EF4444',
  },
  warnText: { color: '#FCA5A5', fontSize: 12 },
  listContent: { padding: 16, gap: 12 },
  card: {
    backgroundColor: '#111A2E',
    borderRadius: 14,
    borderWidth: 1,
    borderColor: '#1E293B',
    padding: 14,
    gap: 8,
  },
  rowBetween: { flexDirection: 'row', justifyContent: 'space-between', alignItems: 'center' },
  stateChip: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  stateDot: { width: 8, height: 8, borderRadius: 4 },
  stateText: { fontSize: 12, fontWeight: '700' },
  timeText: { color: '#64748B', fontSize: 12 },
  titleText: { color: '#F8FAFC', fontSize: 15, fontWeight: '700', lineHeight: 22 },
  summaryText: { color: '#94A3B8', fontSize: 13, lineHeight: 19 },
  mutedText: { color: '#94A3B8', fontSize: 13 },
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
  modalTitle: { color: '#F8FAFC', fontSize: 17, fontWeight: '700' },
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
  modelRow: { flexDirection: 'row', gap: 8 },
  modelChip: {
    flex: 1,
    paddingVertical: 8,
    borderRadius: 10,
    backgroundColor: '#0B1220',
    borderWidth: 1,
    borderColor: '#334155',
    alignItems: 'center',
  },
  modelChipActive: { backgroundColor: '#2563EB', borderColor: '#2563EB' },
  modelChipText: { color: '#94A3B8', fontSize: 13, fontWeight: '600' },
  modalActions: { flexDirection: 'row', gap: 10 },
});
