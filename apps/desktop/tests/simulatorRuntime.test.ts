import test from 'node:test';
import assert from 'node:assert/strict';
import { GRID_HEIGHT, GRID_WIDTH } from '@octessera/device-contracts';
import { createSimulatorRuntime } from '../src/runtime/simulatorRuntime';
import { scaleNeoKeyLeds } from '../src/runtime/simulatorSnapshot';
import type { NeoKeyLeds } from '@octessera/device-contracts';
import { fakeRunner } from './simulatorRuntimeOledHarness';

function waitMicrotask(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

function snapshotMessage(
  options: {
    ledsDimmed?: boolean;
  } = {},
) {
  return {
    type: 'snapshot' as const,
    snapshot: {
      leds: {
        width: GRID_WIDTH,
        height: GRID_HEIGHT,
        rgb: Array.from({ length: GRID_WIDTH * GRID_HEIGHT * 3 }, () => 0),
        active: Array.from({ length: GRID_WIDTH * GRID_HEIGHT }, () => false),
      },
      display: {
        title: 'Boot',
      },
      gridInteraction: 'paint' as const,
      neoKeyLeds: {
        back: [221, 130, 205],
        space: [221, 130, 205],
        shift: [67, 68, 71],
        fn: [67, 68, 71],
      } satisfies NeoKeyLeds,
      settings: {
        displayBrightness: 12,
        buttonBrightness: 75,
        masterVolume: 73,
        instruments: [],
        mixer: { buses: [] },
        panPositions: 33,
        ledsDimmed: options.ledsDimmed,
        autoSaveFlash: 'none' as const,
        shiftHeld: false,
        fnHeld: false,
        combinedModifierHeld: false,
        midi: {
          enabled: false,
          outId: null,
          inId: null,
          syncMode: 'internal' as const,
          clockOutEnabled: false,
        },
      },
    },
  };
}

test('runtime requires Tauri native runtime or an injected runner', () => {
  assert.throws(
    () => createSimulatorRuntime(),
    /requires Tauri native runtime or an injected native runner/,
  );
});

test('runtime dispatches hardware input through native dispatch', async () => {
  const seen: any[] = [];
  const runtime = createSimulatorRuntime({
    runner: fakeRunner((message) => {
      seen.push(message);
      return [snapshotMessage()];
    }),
  });

  runtime.dispatch({ type: 'grid_press', x: 1, y: 2 });
  await waitMicrotask();

  assert.deepEqual(seen.at(-1), {
    type: 'device_input',
    input: { type: 'grid_press', x: 1, y: 2 },
  });
});

test('runtime start requests an initial native snapshot', async () => {
  const seen: any[] = [];
  let snapshots = 0;
  const runtime = createSimulatorRuntime({
    runner: fakeRunner((message) => {
      seen.push(message);
      return [snapshotMessage()];
    }),
  });
  runtime.subscribe(() => (snapshots += 1));

  runtime.start();
  await waitMicrotask();

  assert.equal(seen[0].type, 'transport_pulse_step');
  assert.ok(snapshots >= 2);
});

test('runtime coalesces encoder turn bursts', async () => {
  const seen: any[] = [];
  const runtime = createSimulatorRuntime({
    runner: fakeRunner((message) => {
      seen.push(message);
      return [snapshotMessage()];
    }),
  });

  runtime.dispatch({ type: 'encoder_turn', id: 'main', delta: 1 });
  runtime.dispatch({ type: 'encoder_turn', id: 'main', delta: 1 });
  runtime.dispatch({ type: 'encoder_turn', id: 'main', delta: -1 });
  await new Promise((resolve) => setTimeout(resolve, 12));

  assert.deepEqual(seen, [
    {
      type: 'device_input',
      input: { type: 'encoder_turn', id: 'main', delta: 2 },
    },
    {
      type: 'device_input',
      input: { type: 'encoder_turn', id: 'main', delta: -1 },
    },
  ]);
});

test('runtime preserves encoder direction reversals for main and aux', async () => {
  const seen: any[] = [];
  const runtime = createSimulatorRuntime({
    runner: fakeRunner((message) => {
      seen.push(message);
      return [snapshotMessage()];
    }),
  });

  runtime.dispatch({ type: 'encoder_turn', id: 'main', delta: 1 });
  runtime.dispatch({ type: 'encoder_turn', id: 'main', delta: -1 });
  runtime.dispatch({ type: 'encoder_turn', id: 'aux2', delta: -1 });
  runtime.dispatch({ type: 'encoder_turn', id: 'aux2', delta: 1 });
  await new Promise((resolve) => setTimeout(resolve, 12));
  await waitMicrotask();
  await waitMicrotask();

  assert.deepEqual(seen, [
    {
      type: 'device_input',
      input: { type: 'encoder_turn', id: 'main', delta: 1 },
    },
    {
      type: 'device_input',
      input: { type: 'encoder_turn', id: 'main', delta: -1 },
    },
    {
      type: 'device_input',
      input: { type: 'encoder_turn', id: 'aux2', delta: -1 },
    },
    {
      type: 'device_input',
      input: { type: 'encoder_turn', id: 'aux2', delta: 1 },
    },
  ]);
});

test('runtime coalesces encoder turns while a dispatch is in flight', async () => {
  const seen: any[] = [];
  const releaseFirst: Array<() => void> = [];
  const runtime = createSimulatorRuntime({
    runner: {
      ...fakeRunner(() => []),
      dispatchRuntime: (message) =>
        new Promise((resolve) => {
          seen.push(message);
          if (seen.length === 1) releaseFirst.push(resolve);
          else resolve();
        }),
    },
  });

  runtime.dispatch({ type: 'encoder_turn', id: 'main', delta: 1 });
  await new Promise((resolve) => setTimeout(resolve, 12));
  runtime.dispatch({ type: 'encoder_turn', id: 'main', delta: 1 });
  runtime.dispatch({ type: 'encoder_turn', id: 'main', delta: 1 });
  await new Promise((resolve) => setTimeout(resolve, 12));

  assert.deepEqual(seen, [
    {
      type: 'device_input',
      input: { type: 'encoder_turn', id: 'main', delta: 1 },
    },
  ]);

  releaseFirst[0]!();
  await waitMicrotask();
  await waitMicrotask();
  await new Promise((resolve) => setTimeout(resolve, 12));

  assert.deepEqual(seen, [
    {
      type: 'device_input',
      input: { type: 'encoder_turn', id: 'main', delta: 1 },
    },
    {
      type: 'device_input',
      input: { type: 'encoder_turn', id: 'main', delta: 2 },
    },
  ]);
});

test('runtime applies native ledsDimmed to desktop NeoKey LEDs', async () => {
  const runtime = createSimulatorRuntime({
    runner: fakeRunner(() => [snapshotMessage({ ledsDimmed: true })]),
  });
  runtime.start();
  await waitMicrotask();

  runtime.dispatch({ type: 'grid_press', x: 1, y: 2 });
  await waitMicrotask();

  assert.deepEqual(
    runtime.getSnapshot().neoKeyLeds.space,
    [221, 130, 205].map((channel) =>
      Math.floor((channel * 600 + 5000) / 10000),
    ),
  );
});

test('display off does not dim desktop NeoKey LEDs', async () => {
  const runtime = createSimulatorRuntime({
    runner: fakeRunner(() => [snapshotMessage({ ledsDimmed: false })]),
  });
  runtime.start();
  await waitMicrotask();

  runtime.dispatch({ type: 'grid_press', x: 1, y: 2 });
  await waitMicrotask();

  assert.deepEqual(
    runtime.getSnapshot().neoKeyLeds.space,
    [221, 130, 205].map((channel) =>
      Math.floor((channel * 7500 + 5000) / 10000),
    ),
  );
});

test('desktop NeoKey basis-point scaling matches normal and dimmed brightness', () => {
  const leds = {
    back: [255, 128, 1] as [number, number, number],
    space: [255, 128, 1] as [number, number, number],
    shift: [255, 128, 1] as [number, number, number],
    fn: [255, 128, 1] as [number, number, number],
  };
  for (const brightness of [0, 10, 75, 100]) {
    for (const dimmed of [false, true]) {
      const basisPoints = dimmed
        ? brightness === 0
          ? 0
          : Math.max(brightness * 8, 400)
        : brightness * 100;
      const expected = [255, 128, 1].map((channel) =>
        Math.floor((channel * basisPoints + 5000) / 10000),
      );
      assert.deepEqual(
        scaleNeoKeyLeds(leds, brightness, dimmed).back,
        expected,
      );
    }
  }
});
