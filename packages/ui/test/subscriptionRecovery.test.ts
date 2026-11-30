// 运行：cd packages/ui && node --import tsx --test test/subscriptionRecovery.test.ts
// 覆盖两个 v4 订阅 store 的 recovery FSM（2026-11-14 回归）：
//   1. 恢复帧丢失（ACK 到了、帧没到）→ 先原样补要一次 forceSnapshot resync；
//   2. 补要的窗口仍无帧 → 才 fail-closed（fault.subscription.recoveryFrameTimedOut）。
// 现场背景：恢复帧走 bus 广播、ACK 走 RPC 响应，挤兑/重连窗口可能只活下来 ACK；
// 旧逻辑一次丢帧就打死整个 pane/侧栏。
import test from "node:test";
import assert from "node:assert/strict";

import { ConversationProjectionStore } from "../src/v4/conversationProjectionStore.js";
import { SessionsIndexStore } from "../src/v4/sessionsIndexStore.js";

const TOPIC = "conversation/session-1";
const SIX_TOPIC = "sessions-index//ws";

function conversationDeltaFrame() {
  return {
    topic: TOPIC,
    subscriptionId: "sub-1",
    fromSeq: 0,
    toSeq: 1,
    deliveryKind: "online",
    payload: { kind: "deltas", deltas: [] },
  } as never;
}

function conversationRecoveryFrame() {
  return {
    topic: TOPIC,
    subscriptionId: "sub-1",
    fromSeq: 0,
    toSeq: 1,
    deliveryKind: "recovery",
    payload: {
      kind: "snapshot",
      snapshot: { logEpoch: "epoch-1", seq: 1, rows: { window: [] } },
    },
  } as never;
}

function sixDeltaFrame() {
  return {
    topic: SIX_TOPIC,
    subscriptionId: "six-sub-1",
    fromSeq: 0,
    toSeq: 1,
    deliveryKind: "online",
    payload: {
      kind: "deltas",
      deltas: [{ op: "session.upserted", session: { sessionId: "s1", title: "One" } }],
    },
  } as never;
}

function sixRecoveryFrame() {
  return {
    topic: SIX_TOPIC,
    subscriptionId: "six-sub-1",
    fromSeq: 0,
    toSeq: 1,
    deliveryKind: "recovery",
    payload: {
      kind: "snapshot",
      snapshot: { protocolVersion: 1, workspaceId: "/ws", logEpoch: "epoch-1", sessions: [] },
    },
  } as never;
}

interface ConversationFake {
  transport: never;
  calls: { subscribe: number; resync: number; unsubscribe: number };
  deliverFrame: (frame: unknown) => void;
}

function makeConversationFake(onResync?: (call: number) => void): ConversationFake {
  const calls = { subscribe: 0, resync: 0, unsubscribe: 0 };
  const frameListeners = new Set<(frame: never, context?: { deliveryKind: string }) => void>();
  const transport = {
    subscribe: async () => {
      calls.subscribe += 1;
      return { ack: { subscriptionId: "sub-1", mode: "snapshot", logEpoch: "epoch-1" } };
    },
    activate: () => {},
    resync: async () => {
      calls.resync += 1;
      onResync?.(calls.resync);
      return { ack: { subscriptionId: "sub-1", mode: "snapshot", logEpoch: "epoch-1" } };
    },
    unsubscribe: async () => {
      calls.unsubscribe += 1;
    },
    onFrame: (listener: never) => {
      frameListeners.add(listener);
      return () => frameListeners.delete(listener);
    },
    onAssemblyFault: () => () => {},
    onRuntimeRestart: () => () => {},
  };
  return {
    transport: transport as never,
    calls,
    deliverFrame: (frame: unknown) => {
      for (const listener of frameListeners) {
        listener(frame as never, {
          deliveryKind: (frame as { deliveryKind: string }).deliveryKind,
        });
      }
    },
  };
}

interface SixFake {
  transport: never;
  calls: { subscribe: number; resync: number; unsubscribe: number };
  deliverFrame: (frame: unknown) => void;
}

function makeSessionsIndexFake(onResync?: (call: number) => void): SixFake {
  const calls = { subscribe: 0, resync: 0, unsubscribe: 0 };
  const frameListeners = new Set<(frame: never, context?: { deliveryKind: string }) => void>();
  const transport = {
    subscribe: async () => {
      calls.subscribe += 1;
      return { ack: { subscriptionId: "six-sub-1", mode: "snapshot", logEpoch: "epoch-1" } };
    },
    activate: () => {},
    resync: async () => {
      calls.resync += 1;
      onResync?.(calls.resync);
      return { ack: { subscriptionId: "six-sub-1", mode: "snapshot", logEpoch: "epoch-1" } };
    },
    unsubscribe: async () => {
      calls.unsubscribe += 1;
    },
    onFrame: (listener: never) => {
      frameListeners.add(listener);
      return () => frameListeners.delete(listener);
    },
    onAssemblyFault: () => () => {},
    onRuntimeRestart: () => () => {},
  };
  return {
    transport: transport as never,
    calls,
    deliverFrame: (frame: unknown) => {
      for (const listener of frameListeners) {
        listener(frame as never, {
          deliveryKind: (frame as { deliveryKind: string }).deliveryKind,
        });
      }
    },
  };
}

test("conversation store re-requests the recovery frame once when it is lost, then heals", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  let recoveryFrameSeen = false;
  const fake = makeConversationFake((call) => {
    if (call >= 2 && !recoveryFrameSeen) {
      // 第二次 resync：恢复帧这次真的送达（第一次被 bus 丢掉的世界）。
      recoveryFrameSeen = true;
      fake.deliverFrame(conversationRecoveryFrame());
    }
  });
  const store = new ConversationProjectionStore(TOPIC, fake.transport);
  await store.connect();
  assert.equal(store.getState().status, "live");

  // 初始帧丢失：直接来一条 delta（尚无 applied base）→ 触发 forceSnapshot 恢复。
  store.handleFrame(conversationDeltaFrame(), { deliveryKind: "online" });
  await Promise.resolve();
  assert.equal(fake.calls.resync, 1, "the lost initial must trigger one forceSnapshot resync");

  // ACK 已回、恢复帧没来：第一个 30s 窗口到期 → 自动补要一次，而不是直接 fail-closed。
  t.mock.timers.tick(30_000);
  await Promise.resolve();
  assert.equal(
    fake.calls.resync,
    2,
    "the recovery-frame timeout must re-issue the forceSnapshot resync once",
  );
  assert.equal(store.getState().status, "live", "the retried recovery must heal the store");
  assert.equal(store.getState().lastError, null);
  assert.equal(fake.calls.unsubscribe, 0, "a healing store must not be torn down");
});

test("conversation store fails closed only after the retry window still has no recovery frame", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const fake = makeConversationFake();
  const store = new ConversationProjectionStore(TOPIC, fake.transport);
  await store.connect();
  store.handleFrame(conversationDeltaFrame(), { deliveryKind: "online" });
  await Promise.resolve();
  assert.equal(fake.calls.resync, 1);

  t.mock.timers.tick(30_000);
  await Promise.resolve();
  assert.equal(fake.calls.resync, 2, "the first timeout must retry, not fail");

  t.mock.timers.tick(30_000);
  await Promise.resolve();
  assert.equal(fake.calls.resync, 2, "the retry is the last automatic attempt");
  assert.equal(store.getState().status, "error", "the store must fail closed eventually");
  assert.ok(
    (store.getState().lastError ?? "").includes("fault.subscription.recoveryFrameTimedOut"),
    `unexpected lastError: ${store.getState().lastError}`,
  );
});

test("sessions-index store re-requests the recovery frame once when it is lost, then heals", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  let recoveryFrameSeen = false;
  const fake = makeSessionsIndexFake((call) => {
    if (call >= 2 && !recoveryFrameSeen) {
      recoveryFrameSeen = true;
      fake.deliverFrame(sixRecoveryFrame());
    }
  });
  const store = new SessionsIndexStore();
  await store.connect(fake.transport);
  assert.equal(store.getStatus(), "live");

  store.handleFrame(sixDeltaFrame(), { deliveryKind: "online" });
  await Promise.resolve();
  assert.equal(fake.calls.resync, 1, "the lost initial must trigger one forceSnapshot resync");

  t.mock.timers.tick(30_000);
  await Promise.resolve();
  assert.equal(fake.calls.resync, 2, "the recovery-frame timeout must re-issue the resync once");
  assert.equal(store.getStatus(), "live", "the retried recovery must heal the store");
});

test("sessions-index store fails closed only after the retry window still has no recovery frame", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const fake = makeSessionsIndexFake();
  const store = new SessionsIndexStore();
  await store.connect(fake.transport);
  store.handleFrame(sixDeltaFrame(), { deliveryKind: "online" });
  await Promise.resolve();
  assert.equal(fake.calls.resync, 1);

  t.mock.timers.tick(30_000);
  await Promise.resolve();
  assert.equal(fake.calls.resync, 2, "the first timeout must retry, not fail");

  t.mock.timers.tick(30_000);
  await Promise.resolve();
  assert.equal(fake.calls.resync, 2, "the retry is the last automatic attempt");
  assert.equal(store.getStatus(), "error", "the store must fail closed eventually");
});
