import test from 'node:test';
import assert from 'node:assert/strict';
import {
  GRID_HEIGHT,
  GRID_WIDTH,
  OLED_HEIGHT,
  OLED_WIDTH,
  type RuntimeSnapshot,
} from '@octessera/device-contracts';
import { gridLedColor } from '../src/ui/gridLedColor';

function frame(
  rgb: readonly number[],
  settings: RuntimeSnapshot['settings'],
  active = true,
): RuntimeSnapshot {
  return {
    oled: {
      width: OLED_WIDTH,
      height: OLED_HEIGHT,
      format: 'rgb565be',
      pixels: new Uint8Array(OLED_WIDTH * OLED_HEIGHT * 2),
    },
    leds: {
      width: GRID_WIDTH,
      height: GRID_HEIGHT,
      rgb: [
        ...rgb,
        ...Array.from(
          { length: GRID_WIDTH * GRID_HEIGHT * 3 - rgb.length },
          () => 0,
        ),
      ],
      active: Array.from({ length: GRID_WIDTH * GRID_HEIGHT }, () => active),
    },
    display: { title: 'Boot' },
    neoKeyLeds: {
      back: [0, 0, 0],
      space: [0, 0, 0],
      shift: [0, 0, 0],
      fn: [0, 0, 0],
    },
    gridInteraction: 'paint',
    settings,
  };
}

const settings = (
  overrides: Partial<NonNullable<RuntimeSnapshot['settings']>>,
): NonNullable<RuntimeSnapshot['settings']> => ({
  displayBrightness: 12,
  gridBrightness: 100,
  buttonBrightness: 75,
  ...overrides,
});

test('desktop grid LED color applies grid brightness', () => {
  assert.deepEqual(
    gridLedColor(frame([255, 212, 71], settings({ gridBrightness: 50 })), 0),
    { r: 128, g: 106, b: 36 },
  );
});

test('desktop grid LED color keeps black black', () => {
  assert.deepEqual(
    gridLedColor(frame([0, 0, 0], settings({ gridBrightness: 0 })), 0),
    { r: 0, g: 0, b: 0 },
  );
});

test('desktop grid LED color renders inactive LED rgb', () => {
  assert.deepEqual(
    gridLedColor(
      frame([99, 210, 63], settings({ gridBrightness: 100 }), false),
      0,
    ),
    { r: 99, g: 210, b: 63 },
  );
});

test('desktop grid LED color is dark at zero brightness like the boards', () => {
  assert.deepEqual(
    gridLedColor(frame([99, 210, 63], settings({ gridBrightness: 0 })), 0),
    { r: 0, g: 0, b: 0 },
  );
});

test('desktop grid LED color shows faint colors as faint as the boards do', () => {
  assert.deepEqual(
    gridLedColor(frame([25, 25, 26], settings({ gridBrightness: 25 })), 0),
    { r: 6, g: 6, b: 7 },
  );
});

test('desktop grid LED color dims like the boards, with their floor', () => {
  assert.deepEqual(
    gridLedColor(
      frame(
        [200, 100, 50],
        settings({ gridBrightness: 100, ledsDimmed: true }),
      ),
      0,
    ),
    { r: 16, g: 8, b: 4 },
  );
  assert.deepEqual(
    gridLedColor(
      frame([200, 100, 50], settings({ gridBrightness: 25, ledsDimmed: true })),
      0,
    ),
    { r: 8, g: 4, b: 2 },
  );
});
