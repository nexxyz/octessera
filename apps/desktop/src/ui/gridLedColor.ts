import type { RuntimeSnapshot } from '@octessera/device-contracts';

const DIMMED_LED_FACTOR = 0.08;
const MIN_DIMMED_LED_FACTOR = 0.04;

type GridLedColor = { r: number; g: number; b: number };

/** The grid LED as the boards drive it: scaled by Grid Bright, Dim Timer dimming with its floor. */
export function gridLedColor(
  frame: RuntimeSnapshot,
  index: number,
): GridLedColor {
  const offset = index * 3;
  const factor = ledFactor(
    brightnessScale(frame.settings?.gridBrightness),
    frame.settings?.ledsDimmed ?? false,
  );
  const [r, g, b] = [0, 1, 2].map((channel) =>
    Math.round(
      Math.min(255, Math.max(0, frame.leds.rgb[offset + channel] ?? 0)) *
        factor,
    ),
  );
  return { r, g, b };
}

function brightnessScale(value: number | undefined): number {
  return value === undefined ? 1 : Math.min(100, Math.max(0, value)) / 100;
}

function ledFactor(brightness: number, dimmed: boolean): number {
  if (!dimmed || brightness <= 0) return brightness;
  return Math.max(brightness * DIMMED_LED_FACTOR, MIN_DIMMED_LED_FACTOR);
}
