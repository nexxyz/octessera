import test from "node:test";
import assert from "node:assert/strict";

import {
  GRID_DOMAIN,
  AUX_ENCODER_COUNT,
  GRID_HEIGHT,
  GRID_WIDTH,
  OLED_HEIGHT,
  OLED_WIDTH,
  PAN_POSITION_COUNT,
  type OledFrame,
} from "../src/index";
import { PLATFORM_CAPS } from "../src/platformCapabilities.generated";

test("grid constants are 8x8", () => {
  assert.equal(GRID_WIDTH, 8);
  assert.equal(GRID_HEIGHT, 8);
});

test("platform capabilities match the hardware profile", () => {
  assert.deepEqual(PLATFORM_CAPS, {
    gridWidth: 8,
    gridHeight: 8,
    layerCount: 8,
    instrumentCount: 8,
    sampleSlotCount: 8,
    audioSampleRate: 44100,
    audioRenderQuantumFrames: 128,
    synthVoiceLaneCapacity: 128,
    sampleVoiceLaneCapacity: 128,
    maxSampleVoices: 128,
    maxSynthVoicesPerSlot: 32,
    maxSampleVoicesPerSlot: 32,
    busCount: 4,
    globalFxSlotCount: 2,
    auxEncoderCount: 3,
    playFxMaxConcurrent: 2,
    scanSectionCounts: [1, 2, 4, 8],
    panPositionCount: 33,
    oledWidth: 128,
    oledHeight: 128,
  });
  assert.equal(AUX_ENCODER_COUNT, PLATFORM_CAPS.auxEncoderCount);
  assert.equal(PAN_POSITION_COUNT, PLATFORM_CAPS.panPositionCount);
  assert.equal(OLED_WIDTH, PLATFORM_CAPS.oledWidth);
  assert.equal(OLED_HEIGHT, PLATFORM_CAPS.oledHeight);
});

test("OLED framebuffer uses device contract rgb565be dimensions", () => {
  const frame: OledFrame = {
    width: OLED_WIDTH,
    height: OLED_HEIGHT,
    format: "rgb565be",
    pixels: new Uint8Array(OLED_WIDTH * OLED_HEIGHT * 2),
  };
  assert.equal(frame.pixels.length, OLED_WIDTH * OLED_HEIGHT * 2);
});

test("grid domain clamps and floors input tiles", () => {
  const a = GRID_DOMAIN.toLogicalTile({ x: -1.4, y: 999.2 });
  assert.equal(a.x, 0);
  assert.equal(a.y, 0);
});

test("grid domain display conversion is consistent", () => {
  const tile = GRID_DOMAIN.toLogicalTile({ x: 1, y: 2 });
  assert.equal(tile.x, 1);
  assert.equal(tile.y, 5);
  const back = GRID_DOMAIN.toDisplayTile(tile);
  assert.equal(back.x, 1);
  assert.equal(back.y, 2);
  assert.equal(GRID_DOMAIN.toDisplayIndex(tile), 2 * GRID_WIDTH + 1);
});

test("grid display conversion preserves lower-left logical origin", () => {
  assert.deepEqual(GRID_DOMAIN.toLogicalTile({ x: 0, y: 0 }), { x: 0, y: 7 });
  assert.deepEqual(GRID_DOMAIN.toLogicalTile({ x: 7, y: 0 }), { x: 7, y: 7 });
  assert.deepEqual(GRID_DOMAIN.toLogicalTile({ x: 0, y: 7 }), { x: 0, y: 0 });
  assert.deepEqual(GRID_DOMAIN.toLogicalTile({ x: 7, y: 7 }), { x: 7, y: 0 });
});
