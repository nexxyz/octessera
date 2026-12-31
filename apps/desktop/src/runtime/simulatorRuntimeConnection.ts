import {
  type DeviceInput,
  type RuntimeHostMessage,
  type RuntimeRunnerMessage,
} from '@octessera/device-contracts';
import {
  tauriCoreRunner,
  type RuntimeRunnerClient,
} from './runner/tauriCoreRunner';

type EncoderTurnInput = Extract<DeviceInput, { type: 'encoder_turn' }>;
type EncoderId = NonNullable<EncoderTurnInput['id']>;

type RuntimeConnection = {
  dispatchInput(input: DeviceInput): void;
  dispatchEncoderTurn(input: EncoderTurnInput): void;
  start(): void;
  stop(): void;
};

type RuntimeConnectionOptions = {
  runner?: RuntimeRunnerClient;
  applyMessages: (messages: RuntimeRunnerMessage[]) => void;
  reportIpcFailure: (message: string) => void;
};

export function createRuntimeConnection(
  options: RuntimeConnectionOptions,
): RuntimeConnection {
  const isTauri =
    typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
  const runner = options.runner ?? (isTauri ? tauriCoreRunner : null);
  if (!runner) {
    throw new Error(
      'Desktop runtime requires Tauri native runtime or an injected native runner',
    );
  }
  const { dispatchRuntime, listenRuntimeMessages } = runner;
  let stopListening: (() => void) | null = null;
  const pendingEncoderTurns: Array<{ id: EncoderId; delta: number }> = [];
  let pendingEncoderTimer: ReturnType<typeof setTimeout> | null = null;
  const queuedRuntimeMessages: RuntimeHostMessage[] = [];
  let runtimeDispatchInFlight = false;

  function reportFailure(message: string, error: unknown): void {
    console.error(`[Runtime] ${message}`, error);
    options.reportIpcFailure(message);
  }

  function listenToRuntime(): Promise<void> {
    let active = true;
    const listening = listenRuntimeMessages((messages) => {
      if (active) options.applyMessages(messages);
    });
    stopListening = () => {
      active = false;
      void listening.then(
        (unlisten) => unlisten(),
        () => {},
      );
    };
    return listening.then(() => {});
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
    runtimeDispatchInFlight = true;
    void dispatchRuntime(message)
      .catch((error) =>
        reportFailure('That input did not reach the runtime.', error),
      )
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
    start() {
      void listenToRuntime().then(
        () =>
          dispatchRuntime({
            type: 'transport_pulse_step',
            pulses: 0,
            source: 'internal',
            requestSnapshot: true,
          }).catch((error) =>
            reportFailure('The runtime did not start.', error),
          ),
        (error) => reportFailure('Could not listen to the runtime.', error),
      );
    },
    stop() {
      flushPendingEncoderTurns(true);
      stopListening?.();
      stopListening = null;
    },
  };
}
