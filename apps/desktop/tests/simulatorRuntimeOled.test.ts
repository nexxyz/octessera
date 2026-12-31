import assert from 'node:assert/strict';
import test from 'node:test';
import { invalidOledFrameCopy } from '../src/ui/RuntimeStatusToaster';
import {
  harness,
  oledFrame,
  pixelBytes,
  send,
  shownFrameHarness,
  snapshot,
} from './simulatorRuntimeOledHarness';

test('simulator bootstraps a black OLED and shows the first native frame', async () => {
  const result = await harness();
  assert.equal(result.runtime.getSnapshot().oledFrameAvailable, false);
  assert.ok(pixelBytes(result).every((byte) => byte === 0));

  await send(result, [oledFrame(0x23), snapshot()]);
  assert.equal(result.runtime.getSnapshot().oledFrameInvalid, false);
  assert.equal(result.runtime.getSnapshot().oledFrameAvailable, true);
  assert.ok(pixelBytes(result).every((byte) => byte === 0x23));
});

test('batches publish in order, each frame with its semantic snapshot', async () => {
  const result = await shownFrameHarness();
  const observed: Array<{ title: string; firstPixel: number }> = [];
  result.runtime.subscribe((current) => {
    observed.push({
      title: current.frame.display.title,
      firstPixel: current.frame.oled.pixels[0]!,
    });
  });

  result.emit([oledFrame(0x22), snapshot('Two')]);
  result.emit([snapshot('Same frame')]);
  result.emit([oledFrame(0x33), snapshot('Three')]);

  assert.deepEqual(observed, [
    { title: 'Boot', firstPixel: 0x11 },
    { title: 'Two', firstPixel: 0x22 },
    { title: 'Same frame', firstPixel: 0x22 },
    { title: 'Three', firstPixel: 0x33 },
  ]);
});

test('a malformed frame keeps the last good pixels until the next valid one', async () => {
  const result = await shownFrameHarness();
  await send(result, [
    { ...oledFrame(0x22), pixelsBase64: 'not-base64!' },
    snapshot('Malformed', 3),
  ]);
  let current = result.runtime.getSnapshot();
  assert.equal(current.oledFrameInvalid, true);
  assert.equal(current.oledFrameAvailable, true);
  assert.equal(current.frame.display.title, 'Malformed');
  assert.equal(current.displayBrightness, 3);
  assert.ok(pixelBytes(result).every((byte) => byte === 0x11));

  await send(result, [oledFrame(0x56), snapshot('Recovered')]);
  current = result.runtime.getSnapshot();
  assert.equal(current.oledFrameInvalid, false);
  assert.ok(pixelBytes(result).every((byte) => byte === 0x56));
});

test('a malformed first frame leaves the display black and keeps the snapshot', async () => {
  const result = await harness();
  await send(result, [
    { ...oledFrame(0x22), pixelsBase64: 'not-base64!' },
    snapshot('Malformed', 7),
  ]);
  const current = result.runtime.getSnapshot();
  assert.equal(current.frame.display.title, 'Malformed');
  assert.equal(current.displayBrightness, 7);
  assert.equal(current.oledFrameInvalid, true);
  assert.equal(current.oledFrameAvailable, false);
  assert.ok(pixelBytes(result).every((byte) => byte === 0));
});

test('semantic and audio-load updates preserve native OLED pixels', async () => {
  const result = await shownFrameHarness();
  const shown = pixelBytes(result);
  await send(result, [snapshot('Changed')]);
  assert.equal(result.runtime.getSnapshot().frame.display.title, 'Changed');
  assert.equal(pixelBytes(result), shown);

  result.emitAudioLoad({
    ratio: 0.9,
    workerUtilization: 0.9,
    missedQuantumFlash: false,
  });
  assert.equal(result.runtime.getSnapshot().audioLoad.workerUtilization, 0.9);
  assert.equal(pixelBytes(result), shown);
});

test('missed quantum status preserves native true and clear transitions', async () => {
  const result = await shownFrameHarness();
  result.emitAudioLoad({
    ratio: 0,
    workerUtilization: 0.9,
    missedQuantumFlash: true,
  });
  assert.equal(result.runtime.getSnapshot().audioLoad.missedQuantumFlash, true);

  result.emitAudioLoad({
    ratio: 0,
    workerUtilization: 0.9,
    missedQuantumFlash: false,
  });
  assert.equal(
    result.runtime.getSnapshot().audioLoad.missedQuantumFlash,
    false,
  );
});

test('an invalid OLED frame says what the display shows instead', () => {
  assert.equal(
    invalidOledFrameCopy(false),
    'OLED frame unavailable; showing blank display.',
  );
  assert.equal(
    invalidOledFrameCopy(true),
    'OLED frame invalid; showing last good frame.',
  );
});
