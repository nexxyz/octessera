import assert from 'node:assert/strict';
import test from 'node:test';
import type { RuntimeRunnerMessage } from '@octessera/device-contracts';
import { createSimulatorRuntime } from '../src/runtime/simulatorRuntime';
import type { AudioLoadStatus } from '../src/audio/audioLoadEvents';
import { fakeRunner, oledFrame, snapshot } from './simulatorRuntimeOledHarness';

const CONTRACT_RUNNER_MESSAGES: RuntimeRunnerMessage[] = [
  {
    type: 'oled_frame',
    width: 128,
    height: 128,
    format: 'rgb565be',
    pixelsBase64: 'A'.repeat(43691) + '=',
  },
  {
    type: 'snapshot',
    snapshot: {
      display: { title: 'Build' },
      leds: {
        width: 8,
        height: 8,
        rgb: Array.from({ length: 64 * 3 }, () => 0),
        active: Array.from({ length: 64 }, () => false),
      },
      gridInteraction: 'paint',
      neoKeyLeds: {
        back: [221, 130, 205],
        space: [221, 130, 205],
        shift: [67, 68, 71],
        fn: [67, 68, 71],
      },
    },
  },
  {
    type: 'runtime_status',
    status: {
      state: 'idle',
      transport: 'stopped',
      currentPpqnPulse: 0,
      pendingResync: false,
      syncSource: 'internal',
    },
  },
];

function getRunnerMessage<T extends RuntimeRunnerMessage['type']>(
  type: T,
): Extract<RuntimeRunnerMessage, { type: T }> {
  const message = CONTRACT_RUNNER_MESSAGES.find(
    (candidate): candidate is Extract<RuntimeRunnerMessage, { type: T }> =>
      candidate.type === type,
  );
  assert.ok(message, `Missing runner message type: ${type}`);
  return message;
}

function waitTurn(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

test('simulator preserves native message ordering in one published response', async () => {
  const seen: Array<{ type: string }> = [];
  const published: Array<{
    title: string;
    oledAvailable: boolean;
    runtimeStatus: string | null;
  }> = [];
  const runtime = createSimulatorRuntime({
    runner: fakeRunner((message) => {
      seen.push({ type: message.type });
      return CONTRACT_RUNNER_MESSAGES;
    }),
  });
  runtime.subscribe((snapshot) => {
    published.push({
      title: snapshot.frame.display.title,
      oledAvailable: snapshot.oledFrameAvailable,
      runtimeStatus: snapshot.runtimeStatus?.state ?? null,
    });
  });
  runtime.start();
  await waitTurn();

  runtime.dispatch({ type: 'grid_press', x: 2, y: 5 });
  await waitTurn();

  assert.deepEqual(seen, [
    { type: 'transport_pulse_step' },
    { type: 'device_input' },
  ]);
  assert.deepEqual(published.at(-1), {
    title: 'Build',
    oledAvailable: true,
    runtimeStatus: 'idle',
  });
});

test('simulator routes native OLED and status updates without desktop interpretation', async () => {
  const runtime = createSimulatorRuntime({
    runner: fakeRunner(
      () =>
        [
          getRunnerMessage('oled_frame'),
          getRunnerMessage('snapshot'),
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
        ] satisfies RuntimeRunnerMessage[],
    ),
  });
  runtime.start();
  await waitTurn();

  runtime.dispatch({ type: 'grid_press', x: 1, y: 1 });
  await waitTurn();

  const snapshot = runtime.getSnapshot();
  assert.equal(snapshot.oledFrameAvailable, true);
  assert.equal(snapshot.runtimeStatus?.state, 'error');
  assert.equal(snapshot.runtimeStatus?.error?.message, 'audio stopped');
});

test('simulator does not create a desktop fallback for native output messages', async () => {
  const outputMessages = [
    {
      type: 'musical_events',
      events: [{ type: 'note_on', channel: 0, note: 60, velocity: 96 }],
    },
    { type: 'audio_commands', commands: [] },
  ] as unknown as RuntimeRunnerMessage[];
  const runtime = createSimulatorRuntime({
    runner: fakeRunner(() => outputMessages),
  });
  runtime.start();
  await waitTurn();

  runtime.dispatch({ type: 'grid_press', x: 1, y: 1 });
  await waitTurn();

  const snapshot = runtime.getSnapshot();
  assert.equal(snapshot.frame.display.title, 'Boot');
  assert.equal(snapshot.runtimeStatus, null);
  assert.equal(snapshot.oledFrameAvailable, false);
});

test('simulator teardown stops transport and native subscriptions', async () => {
  let emit: (messages: RuntimeRunnerMessage[]) => void = () => {};
  let emitAudioLoad: (status: AudioLoadStatus) => void = () => {};
  let unlistenCount = 0;
  const runtime = createSimulatorRuntime({
    runner: {
      dispatchRuntime: async () => {},
      listenRuntimeMessages: async (handler) => {
        emit = handler;
        return () => {
          unlistenCount += 1;
        };
      },
    },
    audioLoadService: {
      listenAudioLoad: async (handler) => {
        emitAudioLoad = handler;
        return () => {
          unlistenCount += 1;
        };
      },
    },
  });
  await waitTurn();

  runtime.start();
  await waitTurn();
  runtime.stop();
  const afterStop = runtime.getSnapshot();
  emit([getRunnerMessage('runtime_status')]);
  emitAudioLoad({
    ratio: 1,
    workerUtilization: 1,
    missedQuantumFlash: false,
  });
  await waitTurn();

  assert.equal(unlistenCount, 2);
  assert.equal(runtime.getSnapshot().runtimeStatus, afterStop.runtimeStatus);
  assert.deepEqual(runtime.getSnapshot().audioLoad, {
    ratio: 0,
    workerUtilization: undefined,
    missedQuantumFlash: false,
  });
});

test('semantic encoder actions use the direct encoder batching route', async () => {
  const seen: Array<{ type: string; input?: unknown }> = [];
  const runtime = createSimulatorRuntime({
    runner: fakeRunner((message) => {
      seen.push(message);
      return [];
    }),
  });

  runtime.dispatch({ type: 'encoder_turn', id: 'main', delta: 1 });
  runtime.dispatch({ type: 'encoder_turn', id: 'main', delta: 1 });
  await new Promise((resolve) => setTimeout(resolve, 12));
  await waitTurn();

  assert.deepEqual(seen, [
    {
      type: 'device_input',
      input: { type: 'encoder_turn', id: 'main', delta: 2 },
    },
  ]);
});

test('desktop applies an audio load message to aggregate and missed-quantum presentation', async () => {
  let emitAudioLoad: (status: AudioLoadStatus) => void = () => {};
  const runtime = createSimulatorRuntime({
    runner: fakeRunner(() => []),
    audioLoadService: {
      listenAudioLoad: async (handler) => {
        emitAudioLoad = handler;
        return () => {};
      },
    },
  });
  const published: boolean[] = [];
  runtime.subscribe((snapshot) => {
    published.push(snapshot.audioLoad.missedQuantumFlash);
  });
  const publishedBeforeLoad = published.length;

  emitAudioLoad({
    ratio: 0.72,
    workerUtilization: 0.9,
    missedQuantumFlash: true,
  });
  await waitTurn();

  assert.deepEqual(runtime.getSnapshot().audioLoad, {
    ratio: 0.72,
    workerUtilization: 0.9,
    missedQuantumFlash: true,
  });
  assert.equal(published.length, publishedBeforeLoad + 1);
  assert.equal(published.at(-1), true);
});

test('events show at once while an input is on its way, and its acknowledgement changes nothing', async () => {
  let acknowledge: () => void = () => {};
  const runner = {
    ...fakeRunner(() => []),
    dispatchRuntime: () =>
      new Promise<void>((resolve) => {
        acknowledge = resolve;
      }),
  };
  const runtime = createSimulatorRuntime({ runner });
  runtime.start();
  await waitTurn();
  const titles: string[] = [];
  runtime.subscribe((current) => titles.push(current.frame.display.title));

  runtime.dispatch({ type: 'grid_press', x: 1, y: 1 });
  runner.emit([oledFrame(0x11), snapshot('Stopped')]);
  runner.emit([snapshot('Playing')]);
  assert.deepEqual(titles.slice(1), ['Stopped', 'Playing']);
  acknowledge();
  await waitTurn();

  assert.deepEqual(titles.slice(1), ['Stopped', 'Playing']);
  assert.equal(runtime.getSnapshot().frame.oled.pixels[0], 0x11);
});

test('an input acknowledged before its event still shows, and lets the next one go', async () => {
  const seen: string[] = [];
  const runner = {
    ...fakeRunner(() => []),
    dispatchRuntime: async (message: { type: string }) => {
      seen.push(message.type);
    },
  };
  const runtime = createSimulatorRuntime({ runner });
  runtime.start();
  await waitTurn();

  runtime.dispatch({ type: 'grid_press', x: 1, y: 1 });
  runtime.dispatch({ type: 'grid_release', x: 1, y: 1 });
  await waitTurn();
  assert.equal(seen.length, 3);
  runner.emit([snapshot('Late')]);

  assert.equal(runtime.getSnapshot().frame.display.title, 'Late');
});

test('simulator requires the native runner', () => {
  assert.throws(
    () => createSimulatorRuntime(),
    /requires Tauri native runtime or an injected native runner/,
  );
});

test('simulator surfaces a failed runtime dispatch as a status toast error', async () => {
  const runtime = createSimulatorRuntime({
    runner: {
      ...fakeRunner(() => []),
      dispatchRuntime: async () => {
        throw new Error('ipc down');
      },
    },
  });
  const originalError = console.error;
  console.error = () => {};
  try {
    runtime.dispatch({ type: 'grid_press', x: 2, y: 5 });
    await waitTurn();
  } finally {
    console.error = originalError;
  }

  const status = runtime.getSnapshot().runtimeStatus;
  assert.equal(status?.state, 'error');
  assert.equal(status?.error?.message, 'That input did not reach the runtime.');
  assert.equal(status?.error?.recovery, 'retry');
});

for (const [failure, message, broken] of [
  [
    'a runtime that cannot be heard',
    'Could not listen to the runtime.',
    'listenRuntimeMessages',
  ],
  [
    'a runtime that refuses the start request',
    'The runtime did not start.',
    'dispatchRuntime',
  ],
] as const) {
  test(`${failure} shows a status toast error at start`, async () => {
    const runtime = createSimulatorRuntime({
      runner: {
        ...fakeRunner(() => []),
        [broken]: async () => {
          throw new Error('ipc down');
        },
      },
    });
    let shown = runtime.getSnapshot().runtimeStatus;
    runtime.subscribe((current) => {
      shown = current.runtimeStatus;
    });
    const originalError = console.error;
    console.error = () => {};
    try {
      runtime.start();
      await waitTurn();
    } finally {
      console.error = originalError;
    }

    assert.equal(shown?.state, 'error');
    assert.equal(shown?.error?.message, message);
    assert.equal(shown?.error?.recovery, 'retry');
    runtime.stop();
  });
}
