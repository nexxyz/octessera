import {
  GRID_HEIGHT,
  GRID_WIDTH,
  OLED_HEIGHT,
  OLED_WIDTH,
  type NeoKeyLeds,
  type NativeRuntimeSnapshot,
  type RuntimeStatus,
} from '@octessera/device-contracts';
import type { SimulatorSnapshot } from './types';

type PresentedState = {
  audioLoad: import('../audio/audioLoadEvents').AudioLoadStatus;
  runtimeStatus: RuntimeStatus | null;
  oledFrameInvalid: boolean;
  oledFrameAvailable: boolean;
  oledPixels: Uint8Array;
};

export function createInitialRuntimeSnapshot(): NativeRuntimeSnapshot {
  const ledCount = GRID_WIDTH * GRID_HEIGHT;
  return {
    leds: {
      width: GRID_WIDTH,
      height: GRID_HEIGHT,
      rgb: Array.from({ length: ledCount * 3 }, () => 0),
      active: Array.from({ length: ledCount }, () => false),
    },
    display: { title: 'Boot' },
    gridInteraction: 'paint',
    neoKeyLeds: {
      back: [221, 130, 205],
      space: [221, 130, 205],
      shift: [67, 68, 71],
      fn: [67, 68, 71],
    },
  };
}

export function snapshotFromCore(
  frame: NativeRuntimeSnapshot,
  state: PresentedState,
): SimulatorSnapshot {
  const settings = frame.settings;
  return {
    frame: {
      ...frame,
      oled: {
        width: OLED_WIDTH,
        height: OLED_HEIGHT,
        format: 'rgb565be',
        pixels: state.oledPixels,
      },
    },
    runtimeStatus: state.runtimeStatus,
    oledFrameInvalid: state.oledFrameInvalid,
    oledFrameAvailable: state.oledFrameAvailable,
    neoKeyLeds: scaleNeoKeyLeds(
      frame.neoKeyLeds,
      settings?.buttonBrightness,
      settings?.ledsDimmed ?? false,
    ),
    displayBrightness: settings?.displayBrightness ?? 12,
    audioLoad: state.audioLoad,
  };
}

export function scaleNeoKeyLeds(
  leds: NeoKeyLeds,
  buttonBrightness: number | undefined,
  dimmed: boolean,
): SimulatorSnapshot['neoKeyLeds'] {
  const brightness = Math.min(
    100,
    Math.max(0, Math.trunc(buttonBrightness ?? 100)),
  );
  const scale = dimmed
    ? brightness === 0
      ? 0
      : Math.max(brightness * 8, 400)
    : brightness * 100;
  const scaleColor = (
    rgb: [number, number, number],
  ): [number, number, number] =>
    rgb.map((channel) => Math.floor((channel * scale + 5000) / 10000)) as [
      number,
      number,
      number,
    ];
  return {
    back: scaleColor(leds.back),
    space: scaleColor(leds.space),
    shift: scaleColor(leds.shift),
    fn: scaleColor(leds.fn),
  };
}
