import test from 'node:test';
import assert from 'node:assert/strict';
import type {
  RuntimeHostMessage,
  RuntimeRunnerMessage,
} from '@octessera/device-contracts';
import { oledFrame, snapshot, wait } from './simulatorRuntimeOledHarness';

type Batch = { seq: number; messages: RuntimeRunnerMessage[] };
type DispatchReply = Batch | Error;

const SUPPRESSION_WINDOW_MS = 130;

const callbacks = new Map<number, (event: unknown) => void>();
let nextCallback = 1;
let calls: string[] = [];
let replies: DispatchReply[] = [];
let emitRuntime: (batch: Batch) => void = () => {};
let runtimeListenGate: Promise<void> = Promise.resolve();

Object.defineProperty(globalThis, 'window', {
  configurable: true,
  writable: true,
  value: {
    __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
    __TAURI_INTERNALS__: {
      transformCallback: (callback: (event: unknown) => void) => {
        const id = nextCallback++;
        callbacks.set(id, callback);
        return id;
      },
      invoke: async (command: string, args?: Record<string, unknown>) => {
        if (command === 'plugin:event|listen') {
          const event = args?.event as string;
          calls.push(`listen:${event}`);
          if (event !== 'runtime_messages') return 1;
          const callback = callbacks.get(args?.handler as number);
          emitRuntime = (payload) =>
            callback?.({ event, id: 2, payload } as unknown);
          await runtimeListenGate;
          calls.push('listening:runtime_messages');
          return 2;
        }
        if (command === 'runtime_dispatch') {
          const message = args?.message as RuntimeHostMessage;
          calls.push(`dispatch:${message.type}`);
          const reply = replies.shift() ?? { seq: 0, messages: [] };
          if (reply instanceof Error) throw reply;
          return reply;
        }
        return undefined;
      },
    },
  },
});

const { createSimulatorRuntime } =
  await import('../src/runtime/simulatorRuntime');

function reset(): void {
  calls = [];
  replies = [];
  runtimeListenGate = Promise.resolve();
}

async function startedRuntime(startReply: Batch) {
  reset();
  replies.push(startReply);
  const runtime = createSimulatorRuntime();
  runtime.start();
  await wait(SUPPRESSION_WINDOW_MS);
  return runtime;
}

test('start shows the snapshot and OLED frame its first request returns', async () => {
  const runtime = await startedRuntime({
    seq: 3,
    messages: [oledFrame(1, 0x22), snapshot(1, 'Home')],
  });

  const shown = runtime.getSnapshot();
  assert.equal(calls.includes('dispatch:transport_pulse_step'), true);
  assert.equal(shown.frame.display.title, 'Home');
  assert.equal(shown.oledFrameAvailable, true);
  assert.equal(shown.oledFrameFault, null);
  assert.equal(shown.frame.oled.pixels[0], 0x22);
  runtime.stop();
});

test('start sends its first request only once the runtime events are heard', async () => {
  reset();
  let openGate: () => void = () => {};
  runtimeListenGate = new Promise((resolve) => {
    openGate = resolve;
  });
  const runtime = createSimulatorRuntime();
  runtime.start();
  await wait(20);
  assert.equal(calls.includes('dispatch:transport_pulse_step'), false);

  openGate();
  await wait();

  assert.deepEqual(
    calls.filter(
      (call) =>
        call.includes('runtime_messages') || call.startsWith('dispatch'),
    ),
    [
      'listen:runtime_messages',
      'listening:runtime_messages',
      'dispatch:transport_pulse_step',
    ],
  );
  runtime.stop();
});

test('runtime events apply in sequence order and an older one never rolls the display back', async () => {
  const runtime = await startedRuntime({
    seq: 1,
    messages: [oledFrame(1, 0x11), snapshot(1, 'Home')],
  });

  emitRuntime({ seq: 3, messages: [oledFrame(2, 0x33), snapshot(2, 'New')] });
  emitRuntime({ seq: 2, messages: [oledFrame(3, 0x44), snapshot(3, 'Old')] });
  await wait();

  const shown = runtime.getSnapshot();
  assert.equal(shown.frame.display.title, 'New');
  assert.equal(shown.frame.oled.pixels[0], 0x33);
  runtime.stop();
});

test('an event older than the last reply lends only its OLED frame to the next snapshot', async () => {
  const runtime = await startedRuntime({
    seq: 5,
    messages: [snapshot(2, 'Reply')],
  });
  assert.equal(runtime.getSnapshot().oledFrameAvailable, false);

  emitRuntime({ seq: 4, messages: [oledFrame(2, 0x55), snapshot(2, 'Old')] });
  await wait();
  assert.equal(runtime.getSnapshot().frame.display.title, 'Reply');

  emitRuntime({ seq: 6, messages: [snapshot(2, 'Later')] });
  await wait();

  const shown = runtime.getSnapshot();
  assert.equal(shown.frame.display.title, 'Later');
  assert.equal(shown.oledFrameAvailable, true);
  assert.equal(shown.oledFrameFault, null);
  assert.equal(shown.frame.oled.pixels[0], 0x55);
  runtime.stop();
});

test('a runtime fault event reaches the status toast', async () => {
  const runtime = await startedRuntime({
    seq: 1,
    messages: [oledFrame(1, 0x11), snapshot(1)],
  });

  emitRuntime({
    seq: 2,
    messages: [
      {
        type: 'runtime_status',
        status: {
          state: 'error',
          transport: 'stopped',
          currentPpqnPulse: 0,
          pendingResync: false,
          syncSource: 'internal',
          error: {
            domain: 'audio',
            code: 'operation_failed',
            operation: 'audio_thread',
            recovery: 'stop_and_silence',
            message: 'audio stopped',
          },
        },
      },
    ],
  });
  await wait();

  assert.equal(
    runtime.getSnapshot().runtimeStatus?.error?.message,
    'audio stopped',
  );
  runtime.stop();
});

test('an input that cannot reach the runtime shows a toast', async () => {
  const runtime = await startedRuntime({
    seq: 1,
    messages: [oledFrame(1, 0x11), snapshot(1)],
  });

  replies.push(new Error('worker gone'));
  const originalError = console.error;
  console.error = () => {};
  runtime.dispatch({ type: 'grid_press', x: 0, y: 0 });
  await wait();
  console.error = originalError;

  assert.equal(
    runtime.getSnapshot().runtimeStatus?.error?.message,
    'That input did not reach the runtime.',
  );
  runtime.stop();
});
