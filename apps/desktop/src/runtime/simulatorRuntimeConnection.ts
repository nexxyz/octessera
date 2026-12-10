import {
  type DeviceInput,
  type RuntimeHostMessage,
  type RuntimeRunnerMessage,
} from '@octessera/device-contracts';
import {
  batchContainsFault,
  createAsyncRuntimeBatchSuppression,
} from './asyncRuntimeBatchSuppression';
import {
  tauriCoreRunner,
  type RuntimeMessagesBatch,
} from './runner/tauriCoreRunner';

type EncoderTurnInput = Extract<DeviceInput, { type: 'encoder_turn' }>;
type EncoderId = NonNullable<EncoderTurnInput['id']>;

type RuntimeConnection = {
  dispatchInput(input: DeviceInput): void;
  dispatchEncoderTurn(input: EncoderTurnInput): void;
  enqueue(message: RuntimeHostMessage): void;
  start(): void;
  stop(): void;
};

export type RuntimeConnectionOptions = {
  runtimeDispatch?: (
    message: RuntimeHostMessage,
  ) => Promise<RuntimeMessagesBatch>;
  asyncRuntimeBatchListener?: (
    handler: (seq: number, messages: RuntimeRunnerMessage[]) => void,
  ) => void;
  processMessages: (
    messages: RuntimeRunnerMessage[],
    allowAsyncOledSplit: boolean,
  ) => boolean;
  publishSnapshot: () => void;
  reportIpcFailure: (message: string) => void;
};

export function shouldApplyRuntimeBatch(
  lastSeq: number,
  seq: number,
  nowMs: number,
  ignoreUntilMs: number,
  messages: RuntimeRunnerMessage[],
): boolean {
  return (
    seq > lastSeq && (nowMs >= ignoreUntilMs || batchContainsFault(messages))
  );
}

export function createRuntimeConnection(
  options: RuntimeConnectionOptions,
): RuntimeConnection {
  const isTauri =
    typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
  const runtimeDispatch =
    options.runtimeDispatch ??
    (isTauri
      ? (message: RuntimeHostMessage) =>
          tauriCoreRunner.dispatchRuntime(message)
      : null);
  if (!runtimeDispatch) {
    throw new Error(
      'Desktop runtime requires Tauri native runtime or an injected native dispatch',
    );
  }
  const dispatchRuntime = runtimeDispatch;
  let lastAsyncRuntimeSeq = 0;
  let directReplySeq = 0;
  let runtimeListenerActive = true;
  let runtimeListenerReady: Promise<void> | null = null;
  let runtimeUnlisten: (() => void) | null = null;
  const asyncBatchSuppression = createAsyncRuntimeBatchSuppression(
    (batch) =>
      applyAsyncRuntimeBatch(batch.seq, batch.messages, performance.now()),
    (seq) => {
      lastAsyncRuntimeSeq = Math.max(lastAsyncRuntimeSeq, seq);
    },
  );
  const pendingEncoderTurns: Array<{ id: EncoderId; delta: number }> = [];
  let pendingEncoderTimer: ReturnType<typeof setTimeout> | null = null;
  const queuedRuntimeMessages: RuntimeHostMessage[] = [];
  let runtimeDispatchInFlight = false;

  function applyAsyncRuntimeBatch(
    seq: number,
    messages: RuntimeRunnerMessage[],
    nowMs: number,
  ): void {
    if (seq <= lastAsyncRuntimeSeq) return;
    if (seq <= directReplySeq && !batchContainsFault(messages)) {
      applyStaleOledFrames([{ seq, messages }]);
      return;
    }
    if (
      asyncBatchSuppression.handleAsyncBatch({ seq, messages }, nowMs) !==
      'apply'
    ) {
      return;
    }
    if (!shouldApplyRuntimeBatch(lastAsyncRuntimeSeq, seq, nowMs, 0, messages))
      return;
    lastAsyncRuntimeSeq = seq;
    options.processMessages(messages, true);
    options.publishSnapshot();
  }

  function applyStaleOledFrames(batches: RuntimeMessagesBatch[]): void {
    const frames = batches.flatMap((batch) => {
      lastAsyncRuntimeSeq = Math.max(lastAsyncRuntimeSeq, batch.seq);
      return batch.messages.filter((message) => message.type === 'oled_frame');
    });
    if (frames.length > 0) options.processMessages(frames, true);
  }

  function takeDirectReply(
    reply: RuntimeMessagesBatch,
  ): RuntimeRunnerMessage[] {
    if (reply.messages.some((message) => message.type === 'snapshot')) {
      directReplySeq = Math.max(directReplySeq, reply.seq);
      applyStaleOledFrames(asyncBatchSuppression.takeQueuedThrough(reply.seq));
    }
    asyncBatchSuppression.rememberDirectResponse(reply.messages);
    return reply.messages;
  }

  function listenForTauriRuntimeMessages(): Promise<void> {
    if (!isTauri || options.runtimeDispatch) return Promise.resolve();
    runtimeListenerReady ??= tauriCoreRunner
      .listenRuntimeMessages((batch) => {
        if (!runtimeListenerActive) return;
        applyAsyncRuntimeBatch(batch.seq, batch.messages, performance.now());
      })
      .then((unlisten) => {
        if (!runtimeListenerActive) {
          runtimeListenerReady = null;
          unlisten();
          return;
        }
        runtimeUnlisten = unlisten;
      })
      .catch((err) => {
        runtimeListenerReady = null;
        console.error('[Runtime] listenRuntimeMessages failed:', err);
        options.reportIpcFailure('Could not listen to the runtime.');
        options.publishSnapshot();
      });
    return runtimeListenerReady;
  }

  if (options.asyncRuntimeBatchListener) {
    options.asyncRuntimeBatchListener((seq, messages) => {
      if (runtimeListenerActive)
        applyAsyncRuntimeBatch(seq, messages, performance.now());
    });
  } else {
    void listenForTauriRuntimeMessages();
  }

  function drainQueuedRuntimeMessages(): void {
    if (runtimeDispatchInFlight) return;
    const message = queuedRuntimeMessages.shift();
    if (!message) {
      if (pendingEncoderTurns.length > 0 && pendingEncoderTimer === null) {
        flushPendingEncoderTurns();
      }
      return;
    }
    asyncBatchSuppression.beginDirectDispatch(performance.now());
    runtimeDispatchInFlight = true;
    void dispatchRuntime(message)
      .then((reply) => {
        asyncBatchSuppression.completeDirectDispatch(
          options.processMessages(takeDirectReply(reply), false),
        );
        options.publishSnapshot();
      })
      .catch((err) => {
        console.error('[Runtime] runtimeDispatch failed:', err);
        options.reportIpcFailure('That input did not reach the runtime.');
        options.publishSnapshot();
      })
      .finally(() => {
        runtimeDispatchInFlight = false;
        drainQueuedRuntimeMessages();
      });
  }

  function flushPendingEncoderTurns(forceQueue = false): void {
    if (pendingEncoderTimer !== null) {
      clearTimeout(pendingEncoderTimer);
      pendingEncoderTimer = null;
    }
    if (
      !forceQueue &&
      (runtimeDispatchInFlight || queuedRuntimeMessages.length > 0)
    ) {
      pendingEncoderTimer = setTimeout(() => flushPendingEncoderTurns(), 8);
      return;
    }
    const turns = pendingEncoderTurns.splice(0);
    for (const { id, delta } of turns) {
      if (delta === 0) continue;
      enqueue({
        type: 'device_input',
        input: { type: 'encoder_turn', id, delta },
      });
    }
  }

  function dispatchEncoderTurn(input: EncoderTurnInput): void {
    const id = input.id ?? 'main';
    const last = pendingEncoderTurns.at(-1);
    if (
      last &&
      last.id === id &&
      Math.sign(last.delta) === Math.sign(input.delta)
    ) {
      last.delta = Math.max(-127, Math.min(127, last.delta + input.delta));
    } else {
      pendingEncoderTurns.push({
        id,
        delta: Math.max(-127, Math.min(127, input.delta)),
      });
    }
    if (pendingEncoderTimer !== null) return;
    pendingEncoderTimer = setTimeout(flushPendingEncoderTurns, 8);
  }

  function enqueue(message: RuntimeHostMessage): void {
    queuedRuntimeMessages.push(message);
    drainQueuedRuntimeMessages();
  }

  return {
    dispatchInput(input) {
      flushPendingEncoderTurns(true);
      enqueue({ type: 'device_input', input });
    },
    dispatchEncoderTurn,
    enqueue,
    start() {
      runtimeListenerActive = true;
      void listenForTauriRuntimeMessages()
        .then(() => {
          asyncBatchSuppression.beginDirectDispatch(performance.now());
          return dispatchRuntime({
            type: 'transport_pulse_step',
            pulses: 0,
            source: 'internal',
            requestSnapshot: true,
          });
        })
        .then((reply) => {
          options.processMessages(takeDirectReply(reply), false);
          asyncBatchSuppression.completeDirectDispatch(true);
          options.publishSnapshot();
        })
        .catch((err) => {
          console.error('[Runtime] initial pulse_step failed:', err);
          options.reportIpcFailure('The runtime did not start.');
          options.publishSnapshot();
        });
      options.publishSnapshot();
    },
    stop() {
      flushPendingEncoderTurns(true);
      asyncBatchSuppression.clear();
      runtimeListenerActive = false;
      if (runtimeUnlisten !== null) {
        runtimeUnlisten();
        runtimeUnlisten = null;
        runtimeListenerReady = null;
      }
    },
  };
}
