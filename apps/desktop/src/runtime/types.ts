import type {
  RuntimeSnapshot,
  RuntimeStatus,
} from '@octessera/device-contracts';

export type SimulatorSnapshot = {
  frame: RuntimeSnapshot;
  runtimeStatus: RuntimeStatus | null;
  oledFrameInvalid: boolean;
  oledFrameAvailable: boolean;
  neoKeyLeds: Record<
    'back' | 'space' | 'shift' | 'fn',
    [number, number, number]
  >;
  audioLoad: import('../audio/audioLoadEvents').AudioLoadStatus;
  displayBrightness: number;
};

export type RuntimeListener = (snapshot: SimulatorSnapshot) => void;
