import test from 'node:test';
import assert from 'node:assert/strict';
import { OLED_HEIGHT, OLED_WIDTH } from '@octessera/device-contracts';
import { oledFramePixels } from '../src/runtime/oledFramePixels';
import { oledFrame } from './simulatorRuntimeOledHarness';

test('a native OLED frame decodes to its exact pixels', () => {
  const pixels = oledFramePixels(oledFrame(0x23));
  assert.equal(pixels?.length, OLED_WIDTH * OLED_HEIGHT * 2);
  assert.ok(pixels.every((byte) => byte === 0x23));
});

test('an OLED frame of another size, format or encoding is malformed', () => {
  const frame = oledFrame(1);
  for (const malformed of [
    { ...frame, width: 127 as never },
    { ...frame, height: 127 as never },
    { ...frame, format: 'rgb565le' as 'rgb565be' },
    { ...frame, pixelsBase64: btoa('\0') },
    { ...frame, pixelsBase64: 'not-base64!' },
    { ...frame, pixelsBase64: undefined as never },
  ]) {
    assert.equal(oledFramePixels(malformed), null);
  }
});
