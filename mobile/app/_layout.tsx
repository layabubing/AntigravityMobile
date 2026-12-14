import React from 'react';
import { Stack } from 'expo-router';
import { StatusBar } from 'expo-status-bar';
import { SafeAreaProvider } from 'react-native-safe-area-context';

import { BridgeProvider } from '../src/context/BridgeContext';

export default function RootLayout() {
  return (
    <SafeAreaProvider>
      <BridgeProvider>
        <StatusBar style="light" />
        <Stack
          screenOptions={{
            headerStyle: { backgroundColor: '#0B1220' },
            headerTintColor: '#F8FAFC',
            contentStyle: { backgroundColor: '#0B1220' },
          }}
        >
          <Stack.Screen name="(tabs)" options={{ headerShown: false }} />
          <Stack.Screen
            name="session/[id]"
            options={{
              title: '会话详情',
              headerBackTitle: '返回',
            }}
          />
        </Stack>
      </BridgeProvider>
    </SafeAreaProvider>
  );
}
