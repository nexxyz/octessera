import { type DeviceInput } from '@octessera/device-contracts';
import {
  TauriAudioLoadService,
  type AudioLoadService,
  type AudioLoadStatus,
} from '../audio/audioLoadEvents';
import type { RuntimeRunnerClient } from './runner/tauriCoreRunner';
import { createRuntimeConnection } from './simulatorRuntimeConnection';
import { createRuntimeLifecycle } from './simulatorRuntimeLifecycle';
import { createRuntimeState } from './simulatorRuntimeState';
import type { RuntimeListener, SimulatorSnapshot } from './types';

type SimulatorRuntime = {
  dispatch(input: DeviceInput): void;
  start(): void;
  stop(): void;
  subscribe(listener: RuntimeListener): () => void;
  getSnapshot(): SimulatorSnapshot;
};

type RuntimeDeps = {
  audioLoadService?: AudioLoadService;
  runner?: RuntimeRunnerClient;
};

export function createSimulatorRuntime(
  deps: RuntimeDeps = {},
): SimulatorRuntime {
  let audioLoad: AudioLoadStatus = {
    ratio: 0,
    workerUtilization: undefined,
    missedQuantumFlash: false,
  };

  const state = createRuntimeState();
  const lifecycle = createRuntimeLifecycle({
    getSnapshot: () => state.getSnapshot(audioLoad),
    onAudioLoad: (status) => {
      const previousMissedQuantum = audioLoad.missedQuantumFlash;
      audioLoad = {
        ratio: Math.max(0, Math.min(2, status.ratio)),
        workerUtilization: status.workerUtilization,
        missedQuantumFlash: status.missedQuantumFlash,
      };
      if (previousMissedQuantum !== status.missedQuantumFlash) {
        lifecycle.publish();
      }
    },
  });

  const connection = createRuntimeConnection({
    runner: deps.runner,
    applyMessages(messages) {
      state.applyMessages(messages);
      lifecycle.publish();
    },
    reportIpcFailure(message) {
      state.reportIpcFailure(message);
      lifecycle.publish();
    },
  });
  lifecycle.listenAudioLoad(
    deps.audioLoadService ?? new TauriAudioLoadService(),
  );

  function dispatchDeviceInput(input: DeviceInput): void {
    if (input.type === 'encoder_turn') {
      connection.dispatchEncoderTurn(input);
    } else {
      connection.dispatchInput(input);
    }
  }

  return {
    dispatch: dispatchDeviceInput,
    start() {
      lifecycle.start();
      connection.start();
    },
    stop() {
      lifecycle.stop(() => connection.stop());
    },
    subscribe: lifecycle.subscribe,
    getSnapshot() {
      return state.getSnapshot(audioLoad);
    },
  };
}
