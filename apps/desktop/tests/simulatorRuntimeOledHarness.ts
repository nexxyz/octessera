import {
  GRID_HEIGHT,
  GRID_WIDTH,
  OLED_HEIGHT,
  OLED_WIDTH,
  type RuntimeHostMessage,
  type RuntimeOledFrameMessage,
  type RuntimeRunnerMessage,
} from '@octessera/device-contracts';
import type { AudioLoadStatus } from '../src/audio/audioLoadEvents';
import type { RuntimeRunnerClient } from '../src/runtime/runner/tauriCoreRunner';
import { createSimulatorRuntime } from '../src/runtime/simulatorRuntime';

const FRAME_BYTES = OLED_WIDTH * OLED_HEIGHT * 2;

export type Harness = {
  runtime: ReturnType<typeof createSimulatorRuntime>;
  setOutput: (messages: RuntimeRunnerMessage[]) => void;
  emit: (messages: RuntimeRunnerMessage[]) => void;
  emitAudioLoad: (status: AudioLoadStatus) => void;
};

/** A native runtime whose answer to each message goes out as an event, before it acknowledges. */
export function fakeRunner(
  answer: (message: RuntimeHostMessage) => RuntimeRunnerMessage[],
): RuntimeRunnerClient & { emit: Harness['emit'] } {
  const handlers = new Set<Harness['emit']>();
  const emit: Harness['emit'] = (messages) => {
    for (const handler of handlers) handler(messages);
  };
  return {
    emit,
    dispatchRuntime: async (message) => emit(answer(message)),
    listenRuntimeMessages: async (handler) => {
      handlers.add(handler);
      return () => handlers.delete(handler);
    },
  };
}

function base64(bytes: Uint8Array): string {
  let binary = '';
  for (let offset = 0; offset < bytes.length; offset += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(offset, offset + 0x8000));
  }
  return btoa(binary);
}

export function oledFrame(fill: number): RuntimeOledFrameMessage {
  return {
    type: 'oled_frame',
    width: OLED_WIDTH,
    height: OLED_HEIGHT,
    format: 'rgb565be',
    pixelsBase64: base64(new Uint8Array(FRAME_BYTES).fill(fill)),
  };
}

export function snapshot(
  title = 'Boot',
  displayBrightness = 12,
): RuntimeRunnerMessage {
  return {
    type: 'snapshot',
    snapshot: {
      display: { title },
      leds: {
        width: GRID_WIDTH,
        height: GRID_HEIGHT,
        rgb: new Array<number>(GRID_WIDTH * GRID_HEIGHT * 3).fill(0),
        active: new Array<boolean>(GRID_WIDTH * GRID_HEIGHT).fill(false),
      },
      gridInteraction: 'paint',
      neoKeyLeds: {
        back: [221, 130, 205],
        space: [221, 130, 205],
        shift: [67, 68, 71],
        fn: [67, 68, 71],
      },
      settings: { displayBrightness, buttonBrightness: 75 },
    },
  };
}

export async function harness(): Promise<Harness> {
  let output: RuntimeRunnerMessage[] = [];
  let emitAudioLoad: Harness['emitAudioLoad'] = () => {};
  const runner = fakeRunner(() => output);
  const runtime = createSimulatorRuntime({
    runner,
    audioLoadService: {
      listenAudioLoad: async (handler) => {
        emitAudioLoad = handler;
        return () => {};
      },
    },
  });
  runtime.start();
  await wait();
  return {
    runtime,
    setOutput: (messages) => {
      output = messages;
    },
    emit: runner.emit,
    emitAudioLoad: (status) => emitAudioLoad(status),
  };
}

export async function send(
  harness: Harness,
  messages: RuntimeRunnerMessage[],
): Promise<void> {
  harness.setOutput(messages);
  harness.runtime.dispatch({ type: 'grid_press', x: 1, y: 1 });
  await wait();
}

export function pixelBytes(harness: Harness): Uint8Array {
  return harness.runtime.getSnapshot().frame.oled.pixels;
}

export async function shownFrameHarness(): Promise<Harness> {
  const result = await harness();
  await send(result, [oledFrame(0x11), snapshot()]);
  return result;
}

export async function wait(milliseconds = 0): Promise<void> {
  await new Promise<void>((resolve) => setTimeout(resolve, milliseconds));
}
