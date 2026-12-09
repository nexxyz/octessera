import {
  createOledFrameRevision,
  GRID_HEIGHT,
  GRID_WIDTH,
  OLED_HEIGHT,
  OLED_WIDTH,
  type NativeRuntimeSnapshot,
  type RuntimeOledFrameMessage,
  type RuntimeRunnerMessage,
} from '@octessera/device-contracts';
import type { AudioLoadStatus } from '../src/audio/audioLoadEvents';
import { createSimulatorRuntime } from '../src/runtime/simulatorRuntime';

const FRAME_BYTES = OLED_WIDTH * OLED_HEIGHT * 2;

export type Harness = {
  runtime: ReturnType<typeof createSimulatorRuntime>;
  setResponse: (messages: RuntimeRunnerMessage[], seq?: number) => void;
  emitAsync: (seq: number, messages: RuntimeRunnerMessage[]) => void;
  emitAudioLoad: (status: AudioLoadStatus) => void;
};

function base64(bytes: Uint8Array): string {
  let binary = '';
  for (let offset = 0; offset < bytes.length; offset += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(offset, offset + 0x8000));
  }
  return btoa(binary);
}

export function oledFrame(
  revision: number,
  fill: number,
): RuntimeOledFrameMessage {
  return {
    type: 'oled_frame',
    revision: createOledFrameRevision(revision),
    width: OLED_WIDTH,
    height: OLED_HEIGHT,
    format: 'rgb565be',
    pixelsBase64: base64(new Uint8Array(FRAME_BYTES).fill(fill)),
  };
}

export function snapshot(
  revision: number | null,
  title = 'Boot',
  displayBrightness = 12,
): RuntimeRunnerMessage {
  const snapshotFields = {
    display: { title },
    leds: {
      width: GRID_WIDTH,
      height: GRID_HEIGHT,
      rgb: new Array<number>(GRID_WIDTH * GRID_HEIGHT * 3).fill(0),
      active: new Array<boolean>(GRID_WIDTH * GRID_HEIGHT).fill(false),
    },
    gridInteraction: 'paint' as const,
    neoKeyLeds: {
      back: [221, 130, 205] as [number, number, number],
      space: [221, 130, 205] as [number, number, number],
      shift: [67, 68, 71] as [number, number, number],
      fn: [67, 68, 71] as [number, number, number],
    },
    settings: {
      displayBrightness,
      buttonBrightness: 75,
      masterVolume: 73,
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
        clockInEnabled: false,
      },
    },
  };
  const withRevision =
    revision === null
      ? snapshotFields
      : {
          ...snapshotFields,
          oledFrameRevision:
            revision > 0
              ? createOledFrameRevision(revision)
              : (revision as unknown as NativeRuntimeSnapshot['oledFrameRevision']),
        };
  return {
    type: 'snapshot',
    snapshot: withRevision as NativeRuntimeSnapshot,
  };
}

export function harness(): Harness {
  let response: RuntimeRunnerMessage[] = [];
  let responseSeq = 0;
  let emitAsync: Harness['emitAsync'] = () => {};
  let emitAudioLoad: Harness['emitAudioLoad'] = () => {};
  const runtime = createSimulatorRuntime({
    runtimeDispatch: async () => ({ seq: responseSeq, messages: response }),
    asyncRuntimeBatchListener: (handler) => {
      emitAsync = handler;
    },
    audioLoadService: {
      listenAudioLoad: async (handler) => {
        emitAudioLoad = handler;
        return () => {};
      },
    },
  });
  return {
    runtime,
    setResponse: (messages, seq = 0) => {
      response = messages;
      responseSeq = seq;
    },
    emitAsync: (seq, messages) => emitAsync(seq, messages),
    emitAudioLoad: (status) => emitAudioLoad(status),
  };
}

export async function send(
  harness: Harness,
  messages: RuntimeRunnerMessage[],
  seq = 0,
): Promise<void> {
  harness.setResponse(messages, seq);
  harness.runtime.dispatch({ type: 'grid_press', x: 1, y: 1 });
  await wait();
}

export function pixelBytes(harness: Harness): Uint8Array {
  return harness.runtime.getSnapshot().frame.oled.pixels;
}

export async function acceptedHarness(revision = 1): Promise<Harness> {
  const result = harness();
  await send(result, [oledFrame(revision, 0x11), snapshot(revision)]);
  return result;
}

export async function wait(milliseconds = 0): Promise<void> {
  await new Promise<void>((resolve) => setTimeout(resolve, milliseconds));
}
