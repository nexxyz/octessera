import test from 'node:test';
import assert from 'node:assert/strict';
import type {
  RuntimeHostMessage,
  RuntimeRunnerMessage,
} from '@octessera/device-contracts';
import { oledFrame, snapshot, wait } from './simulatorRuntimeOledHarness';

type Batch = RuntimeRunnerMessage[];

const callbacks = new Map<number, (event: unknown) => void>();
let nextCallback = 1;
let calls: string[] = [];
let answers: Array<Batch | Error> = [];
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
          const answer = answers.shift() ?? [];
          if (answer instanceof Error) throw answer;
          emitRuntime(answer);
          return undefined;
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
  answers = [];
  runtimeListenGate = Promise.resolve();
}

async function startedRuntime(startOutput: Batch) {
  reset();
  answers.push(startOutput);
  const runtime = createSimulatorRuntime();
  runtime.start();
  await wait();
  return runtime;
}

test('start shows the snapshot and OLED frame its first request brings', async () => {
  const runtime = await startedRuntime([oledFrame(0x22), snapshot('Home')]);

  const shown = runtime.getSnapshot();
  assert.equal(calls.includes('dispatch:transport_pulse_step'), true);
  assert.equal(shown.frame.display.title, 'Home');
  assert.equal(shown.oledFrameAvailable, true);
  assert.equal(shown.oledFrameInvalid, false);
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

test('runtime events apply in the order they arrive', async () => {
  const runtime = await startedRuntime([oledFrame(0x11), snapshot('Home')]);

  emitRuntime([oledFrame(0x22), snapshot('First')]);
  emitRuntime([oledFrame(0x33), snapshot('Second')]);

  const shown = runtime.getSnapshot();
  assert.equal(shown.frame.display.title, 'Second');
  assert.equal(shown.frame.oled.pixels[0], 0x33);
  runtime.stop();
});

test('a runtime that stopped and started again listens anew', async () => {
  const runtime = await startedRuntime([oledFrame(0x11), snapshot('Home')]);
  runtime.stop();
  emitRuntime([snapshot('While stopped')]);
  assert.equal(runtime.getSnapshot().frame.display.title, 'Home');

  answers.push([oledFrame(0x22), snapshot('Again')]);
  runtime.start();
  await wait();
  assert.equal(runtime.getSnapshot().frame.display.title, 'Again');
  assert.equal(runtime.getSnapshot().frame.oled.pixels[0], 0x22);
  runtime.stop();
});

test('a runtime fault event reaches the status toast', async () => {
  const runtime = await startedRuntime([oledFrame(0x11), snapshot()]);

  emitRuntime([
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
  ]);

  assert.equal(
    runtime.getSnapshot().runtimeStatus?.error?.message,
    'audio stopped',
  );
  runtime.stop();
});

test('an input that cannot reach the runtime shows a toast', async () => {
  const runtime = await startedRuntime([oledFrame(0x11), snapshot()]);

  answers.push(new Error('worker gone'));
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
