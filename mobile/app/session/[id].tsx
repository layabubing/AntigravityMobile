import React, { useCallback, useEffect, useRef, useState } from 'react';
import {
  ActivityIndicator,
  Alert,
  KeyboardAvoidingView,
  Platform,
  Pressable,
  ScrollView,
  StyleSheet,
  Text,
  TextInput,
  View,
} from 'react-native';
import { Ionicons } from '@expo/vector-icons';
import { Stack, useLocalSearchParams } from 'expo-router';

import { useBridge } from '../../src/context/BridgeContext';
import type { Conversation, TranscriptMessage } from '../../src/types';
import { formatRelativeTime, runStateLabel, statusColor } from '../../src/utils/format';

const MODELS = ['pro', 'flash', 'flash_lite'] as const;

export default function SessionDetailScreen() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const conversationId = Array.isArray(id) ? id[0] : id;

  const { client, transcriptRevisionMap, refreshConversations } = useBridge();
  const [conversation, setConversation] = useState<Conversation | null>(null);
  const [messages, setMessages] = useState<TranscriptMessage[]>([]);
  const [loading, setLoading] = useState(true);
  const [draft, setDraft] = useState('');
  const [selectedModel, setSelectedModel] = useState<(typeof MODELS)[number]>('pro');
  const [sending, setSending] = useState(false);
  const [showTools, setShowTools] = useState(false);

  const scrollRef = useRef<ScrollView>(null);
  const revision = conversationId ? (transcriptRevisionMap[conversationId] ?? 0) : 0;

  const loadData = useCallback(async () => {
    if (!client || !conversationId) {
      return;
    }
    try {
      const [conv, transcript] = await Promise.all([
        client.getConversation(conversationId),
        client.getTranscript(conversationId, {
          limit: 120,
          includeToolOutputs: showTools,
        }),
      ]);
      setConversation(conv);
      setMessages(transcript.messages);
    } catch (err) {
      Alert.alert('加载会话失败', err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [client, conversationId, showTools]);

  useEffect(() => {
    loadData();
  }, [loadData, revision]);

  const handleSend = async () => {
    if (!client || !conversationId || !draft.trim()) {
      return;
    }
    setSending(true);
    try {
      const content = draft.trim();
      await client.sendMessage(conversationId, {
        content,
        model: selectedModel,
      });
      setDraft('');
      await Promise.all([loadData(), refreshConversations()]);
    } catch (err) {
      Alert.alert('发送任务失败', err instanceof Error ? err.message : String(err));
    } finally {
      setSending(false);
    }
  };

  const title = conversation?.annotations.title || conversation?.state.summary || '会话详情';
  const runState = conversation?.state.runState ?? 'RUN_STATE_IDLE';

  return (
    <KeyboardAvoidingView
      style={styles.container}
      behavior={Platform.OS === 'ios' ? 'padding' : undefined}
      keyboardVerticalOffset={90}
    >
      <Stack.Screen options={{ title: title.slice(0, 26) }} />

      <View style={styles.headerStrip}>
        <View style={styles.stateGroup}>
          <View style={[styles.dot, { backgroundColor: statusColor(runState) }]} />
          <Text style={styles.stateLabel}>{runStateLabel(runState)}</Text>
        </View>
        <View style={styles.headerActions}>
          <Pressable
            style={[styles.toggleBtn, showTools && styles.toggleBtnActive]}
            onPress={() => setShowTools((v) => !v)}
          >
            <Text style={styles.toggleBtnText}>
              {showTools ? '隐藏工具输出' : '显示工具输出'}
            </Text>
          </Pressable>
          <Pressable style={styles.refreshBtn} onPress={loadData}>
            <Ionicons name="refresh" size={16} color="#CBD5E1" />
          </Pressable>
        </View>
      </View>

      {loading ? (
        <View style={styles.center}>
          <ActivityIndicator color="#3B82F6" size="large" />
        </View>
      ) : (
        <ScrollView
          ref={scrollRef}
          style={styles.messagesScroll}
          contentContainerStyle={styles.messagesContent}
          onContentSizeChange={() => scrollRef.current?.scrollToEnd({ animated: true })}
        >
          {messages.length === 0 ? (
            <Text style={styles.emptyText}>当前会话暂无消息记录，请在下方输入任务指令。</Text>
          ) : (
            messages.map((msg) => {
              const isUser = msg.role === 'user';
              return (
                <View
                  key={`${msg.stepIndex}-${msg.entryType}`}
                  style={[
                    styles.bubble,
                    isUser ? styles.userBubble : styles.assistantBubble,
                  ]}
                >
                  <View style={styles.bubbleMeta}>
                    <Text style={styles.roleTag}>
                      {isUser ? '用户' : msg.role === 'tool' ? '工具输出' : msg.model || 'Antigravity'}
                    </Text>
                    <Text style={styles.metaTime}>{formatRelativeTime(msg.createdAt)}</Text>
                  </View>

                  {msg.text ? (
                    <Text style={styles.messageText} selectable>
                      {msg.text}
                    </Text>
                  ) : null}

                  {msg.toolCalls.length > 0 ? (
                    <View style={styles.toolsList}>
                      {msg.toolCalls.map((tc, i) => (
                        <View key={`${tc.name}-${i}`} style={styles.toolBadge}>
                          <Ionicons name="terminal-outline" size={12} color="#93C5FD" />
                          <Text style={styles.toolBadgeText}>{tc.name}</Text>
                        </View>
                      ))}
                    </View>
                  ) : null}
                </View>
              );
            })
          )}
        </ScrollView>
      )}

      <View style={styles.composerContainer}>
        <View style={styles.modelBar}>
          {MODELS.map((m) => (
            <Pressable
              key={m}
              style={[styles.modelPill, selectedModel === m && styles.modelPillActive]}
              onPress={() => setSelectedModel(m)}
            >
              <Text
                style={[
                  styles.modelPillText,
                  selectedModel === m && { color: '#FFFFFF' },
                ]}
              >
                {m}
              </Text>
            </Pressable>
          ))}
        </View>
        <View style={styles.inputRow}>
          <TextInput
            style={styles.composerInput}
            placeholder="向电脑端 Antigravity 发送任务..."
            placeholderTextColor="#64748B"
            multiline
            value={draft}
            onChangeText={setDraft}
          />
          <Pressable
            style={[styles.sendBtn, (!draft.trim() || sending) && { opacity: 0.5 }]}
            disabled={!draft.trim() || sending}
            onPress={handleSend}
          >
            {sending ? (
              <ActivityIndicator size="small" color="#FFFFFF" />
            ) : (
              <Ionicons name="send" size={18} color="#FFFFFF" />
            )}
          </Pressable>
        </View>
      </View>
    </KeyboardAvoidingView>
  );
}

const styles = StyleSheet.create({
  container: { flex: 1, backgroundColor: '#0B1220' },
  center: { flex: 1, justifyContent: 'center', alignItems: 'center' },
  headerStrip: {
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    paddingHorizontal: 14,
    paddingVertical: 10,
    borderBottomWidth: 1,
    borderBottomColor: '#1E293B',
    backgroundColor: '#0F172A',
  },
  stateGroup: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  dot: { width: 8, height: 8, borderRadius: 4 },
  stateLabel: { color: '#E2E8F0', fontSize: 12, fontWeight: '600' },
  headerActions: { flexDirection: 'row', alignItems: 'center', gap: 8 },
  toggleBtn: {
    paddingHorizontal: 10,
    paddingVertical: 5,
    borderRadius: 8,
    backgroundColor: '#1E293B',
  },
  toggleBtnActive: { backgroundColor: '#2563EB' },
  toggleBtnText: { color: '#E2E8F0', fontSize: 11, fontWeight: '600' },
  refreshBtn: { padding: 6 },
  messagesScroll: { flex: 1 },
  messagesContent: { padding: 14, gap: 12 },
  emptyText: { color: '#94A3B8', textAlign: 'center', marginTop: 40 },
  bubble: {
    borderRadius: 14,
    padding: 12,
    gap: 6,
    maxWidth: '92%',
  },
  userBubble: {
    alignSelf: 'flex-end',
    backgroundColor: '#1D4ED8',
  },
  assistantBubble: {
    alignSelf: 'flex-start',
    backgroundColor: '#111A2E',
    borderWidth: 1,
    borderColor: '#1E293B',
  },
  bubbleMeta: {
    flexDirection: 'row',
    justifyContent: 'space-between',
    gap: 12,
  },
  roleTag: { color: '#93C5FD', fontSize: 11, fontWeight: '700' },
  metaTime: { color: '#94A3B8', fontSize: 10 },
  messageText: { color: '#F8FAFC', fontSize: 14, lineHeight: 21 },
  toolsList: { flexDirection: 'row', flexWrap: 'wrap', gap: 6, marginTop: 4 },
  toolBadge: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 4,
    backgroundColor: '#0B1220',
    paddingHorizontal: 8,
    paddingVertical: 4,
    borderRadius: 6,
    borderWidth: 1,
    borderColor: '#334155',
  },
  toolBadgeText: { color: '#93C5FD', fontSize: 11 },
  composerContainer: {
    borderTopWidth: 1,
    borderTopColor: '#1E293B',
    backgroundColor: '#0F172A',
    padding: 12,
    gap: 8,
  },
  modelBar: { flexDirection: 'row', gap: 8 },
  modelPill: {
    paddingHorizontal: 10,
    paddingVertical: 4,
    borderRadius: 999,
    backgroundColor: '#1E293B',
  },
  modelPillActive: { backgroundColor: '#2563EB' },
  modelPillText: { color: '#94A3B8', fontSize: 11, fontWeight: '600' },
  inputRow: { flexDirection: 'row', alignItems: 'flex-end', gap: 8 },
  composerInput: {
    flex: 1,
    minHeight: 42,
    maxHeight: 120,
    backgroundColor: '#0B1220',
    borderWidth: 1,
    borderColor: '#334155',
    borderRadius: 12,
    paddingHorizontal: 12,
    paddingVertical: 10,
    color: '#F8FAFC',
    fontSize: 14,
  },
  sendBtn: {
    width: 42,
    height: 42,
    borderRadius: 12,
    backgroundColor: '#2563EB',
    alignItems: 'center',
    justifyContent: 'center',
  },
});
