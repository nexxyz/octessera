import {
  OLED_HEIGHT,
  OLED_WIDTH,
  type NativeRuntimeSnapshot,
  type RuntimeOledFrameMessage,
  type RuntimeRunnerMessage,
  type RuntimeStatus,
} from '@octessera/device-contracts';
import type { AudioLoadStatus } from '../audio/audioLoadEvents';
import { oledFramePixels } from './oledFramePixels';
import {
  createInitialRuntimeSnapshot,
  snapshotFromCore,
} from './simulatorSnapshot';
import type { SimulatorSnapshot } from './types';

type RuntimeState = {
  applyMessages(messages: RuntimeRunnerMessage[]): void;
  reportIpcFailure(message: string): void;
  getSnapshot(audioLoad: AudioLoadStatus): SimulatorSnapshot;
};

const BLANK_OLED_PIXELS = new Uint8Array(OLED_WIDTH * OLED_HEIGHT * 2);

/** What the runtime last said: its snapshot, its status and the last good OLED frame. */
export function createRuntimeState(): RuntimeState {
  let latestSnapshot: NativeRuntimeSnapshot = createInitialRuntimeSnapshot();
  let runtimeStatus: RuntimeStatus | null = null;
  let oledPixels: Uint8Array | null = null;
  let oledFrameInvalid = false;

  function applyOledFrame(message: RuntimeOledFrameMessage): void {
    const pixels = oledFramePixels(message);
    oledFrameInvalid = pixels === null;
    oledPixels = pixels ?? oledPixels;
  }

  return {
    applyMessages(messages) {
      for (const message of messages) {
        if (message.type === 'oled_frame') {
          applyOledFrame(message);
        } else if (message.type === 'snapshot') {
          latestSnapshot = message.snapshot;
        } else if (message.type === 'runtime_status') {
          runtimeStatus = message.status;
        }
      }
    },
    reportIpcFailure(message) {
      runtimeStatus = {
        state: 'error',
        transport: runtimeStatus?.transport ?? 'stopped',
        currentPpqnPulse: runtimeStatus?.currentPpqnPulse ?? 0,
        pendingResync: runtimeStatus?.pendingResync ?? false,
        syncSource: runtimeStatus?.syncSource ?? 'internal',
        error: {
          domain: 'runtime',
          code: 'unavailable',
          operation: 'runtime_dispatch',
          recovery: 'retry',
          message,
        },
      };
    },
    getSnapshot(audioLoad) {
      return snapshotFromCore(latestSnapshot, {
        audioLoad,
        runtimeStatus,
        oledFrameInvalid,
        oledFrameAvailable: oledPixels !== null,
        oledPixels: oledPixels ?? BLANK_OLED_PIXELS,
      });
    },
  };
}
