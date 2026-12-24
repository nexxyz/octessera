import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  createKeyboardMapper,
  shouldPreventKeyboardDefault,
} from '../src/runtime/inputAdapters/keyboardAdapter';
import { momentaryTileTransition } from '../src/ui/appGridInteraction';

function keyEvent(
  code: string,
  { repeat = false, shiftKey = false, key = '', altGraph = false } = {},
): KeyboardEvent {
  const getModifierState = (name: string) => altGraph && name === 'AltGraph';
  return { code, key, repeat, shiftKey, getModifierState } as KeyboardEvent;
}

const turn = (id: string, delta: number) => ({
  type: 'encoder_turn',
  delta,
  id,
});
const click = (id: string) => ({ type: 'encoder_press', id });
const tile = (type: string, x: number, y: number) => ({ type, x, y });

type MappedKey = {
  code: string;
  input: object | null;
  leftAltInput?: object;
};
const keyboardMap = JSON.parse(
  readFileSync(
    new URL('../../../resources/keyboard-map.json', import.meta.url),
    'utf8',
  ),
) as { keys: MappedKey[]; unmapped: { code: string }[] };

test('every key position plays the map shared with the USB-host keyboard', () => {
  for (const { code, input, leftAltInput } of keyboardMap.keys) {
    assert.deepEqual(
      createKeyboardMapper().keydown(keyEvent(code)),
      input ? [input] : [],
      code,
    );
    assert.equal(shouldPreventKeyboardDefault(keyEvent(code)), true, code);
    if (!leftAltInput) continue;
    const mapper = createKeyboardMapper();
    mapper.keydown(keyEvent('AltLeft'));
    assert.deepEqual(mapper.keydown(keyEvent(code)), [leftAltInput], code);
  }
});

test('unused keys stay unmapped', () => {
  for (const { code } of [...keyboardMap.unmapped, { code: 'F1' }]) {
    assert.deepEqual(createKeyboardMapper().keydown(keyEvent(code)), []);
    assert.equal(shouldPreventKeyboardDefault(keyEvent(code)), false);
  }
});

test('layout characters do not matter, only the key position', () => {
  const mapper = createKeyboardMapper();
  assert.deepEqual(mapper.keydown(keyEvent('KeyQ', { key: 'a' })), [
    turn('aux2', -1),
  ]);
  assert.deepEqual(mapper.keydown(keyEvent('Semicolon', { key: 'm' })), [
    tile('grid_press', 6, 1),
  ]);
});

test('a keyboard grid press sends the same input as a simulator tile press', () => {
  const display = momentaryTileTransition(null, 0, 7).inputs;
  assert.deepEqual(createKeyboardMapper().keydown(keyEvent('KeyC')), [
    display[0],
  ]);
  const topRight = momentaryTileTransition(null, 7, 0).inputs;
  const mapper = createKeyboardMapper();
  mapper.keydown(keyEvent('AltLeft'));
  assert.deepEqual(mapper.keydown(keyEvent('Minus')), [topRight[0]]);
});

test('AltLeft selects the top half and AltRight is ignored', () => {
  const mapper = createKeyboardMapper();
  mapper.keydown(keyEvent('AltRight'));
  assert.deepEqual(mapper.keydown(keyEvent('KeyC')), [
    tile('grid_press', 0, 0),
  ]);
  mapper.keydown(keyEvent('AltLeft'));
  assert.deepEqual(mapper.keydown(keyEvent('KeyV')), [
    tile('grid_press', 1, 4),
  ]);
  mapper.keyup(keyEvent('AltLeft'));
  assert.deepEqual(mapper.keydown(keyEvent('KeyB')), [
    tile('grid_press', 2, 0),
  ]);
});

test('a held tile is released where it was pressed after Alt changes', () => {
  const mapper = createKeyboardMapper();
  assert.deepEqual(mapper.keydown(keyEvent('KeyR')), [
    tile('grid_press', 0, 2),
  ]);
  mapper.keydown(keyEvent('AltLeft'));
  assert.deepEqual(mapper.keyup(keyEvent('KeyR')), [
    tile('grid_release', 0, 2),
  ]);
  assert.deepEqual(mapper.keydown(keyEvent('KeyT')), [
    tile('grid_press', 1, 6),
  ]);
  mapper.keyup(keyEvent('AltLeft'));
  assert.deepEqual(mapper.keyup(keyEvent('KeyT')), [
    tile('grid_release', 1, 6),
  ]);
  assert.deepEqual(mapper.keyup(keyEvent('KeyT')), []);
});

test('repeat is ignored for grid, clicks and buttons but accepted for turns', () => {
  const mapper = createKeyboardMapper();
  for (const code of ['KeyC', 'Digit2', 'Enter', 'NumpadEnter', 'Space']) {
    mapper.keydown(keyEvent(code));
    assert.deepEqual(mapper.keydown(keyEvent(code, { repeat: true })), []);
    assert.deepEqual(mapper.keydown(keyEvent(code)), []);
  }
  for (const [code, action] of [
    ['ArrowDown', turn('main', 1)],
    ['Digit3', turn('aux1', 1)],
    ['KeyA', turn('aux3', -1)],
  ] as const) {
    mapper.keydown(keyEvent(code));
    assert.deepEqual(mapper.keydown(keyEvent(code, { repeat: true })), [
      action,
    ]);
  }
});

test('modifier combos and releases keep their meaning', () => {
  const mapper = createKeyboardMapper();
  assert.deepEqual(mapper.keydown(keyEvent('ShiftLeft', { shiftKey: true })), [
    { type: 'button_shift', pressed: true },
  ]);
  assert.deepEqual(mapper.keydown(keyEvent('Space', { shiftKey: true })), [
    { type: 'button_s', pressed: true },
  ]);
  assert.deepEqual(mapper.keyup(keyEvent('Space')), [
    { type: 'button_s', pressed: false },
  ]);
  assert.deepEqual(mapper.keyup(keyEvent('ShiftLeft')), [
    { type: 'button_shift', pressed: false },
  ]);
  mapper.keydown(keyEvent('Escape'));
  assert.deepEqual(mapper.keyup(keyEvent('Escape')), [
    { type: 'button_a', pressed: false },
  ]);
  mapper.keydown(keyEvent('Enter'));
  assert.deepEqual(mapper.keyup(keyEvent('Enter')), [
    { type: 'encoder_release', id: 'main' },
  ]);
});

test('two keys for one device button press it once and release it with the last key', () => {
  const pairs = [
    ['ShiftLeft', 'ShiftRight', 'button_shift'],
    ['ControlLeft', 'ControlRight', 'button_fn'],
    ['Backspace', 'Escape', 'button_a'],
  ] as const;
  for (const [first, second, type] of pairs) {
    const mapper = createKeyboardMapper();
    assert.deepEqual(mapper.keydown(keyEvent(first)), [
      { type, pressed: true },
    ]);
    assert.deepEqual(mapper.keydown(keyEvent(second)), []);
    assert.deepEqual(mapper.keyup(keyEvent(first)), []);
    assert.deepEqual(mapper.keyup(keyEvent(second)), [
      { type, pressed: false },
    ]);
  }

  const mapper = createKeyboardMapper();
  assert.deepEqual(mapper.keydown(keyEvent('Enter')), [click('main')]);
  assert.deepEqual(mapper.keydown(keyEvent('NumpadEnter')), []);
  assert.deepEqual(mapper.releaseAll(), [
    { type: 'encoder_release', id: 'main' },
  ]);
});

test('focus loss releases every held tile, button and modifier once', () => {
  const mapper = createKeyboardMapper();
  for (const code of ['KeyC', 'Backspace', 'ControlLeft', 'KeyW']) {
    mapper.keydown(keyEvent(code));
  }
  mapper.keydown(keyEvent('AltLeft'));
  mapper.keydown(keyEvent('Slash'));
  assert.deepEqual(mapper.releaseAll(), [
    tile('grid_release', 0, 0),
    { type: 'button_a', pressed: false },
    { type: 'button_fn', pressed: false },
    { type: 'encoder_release', id: 'aux2' },
    tile('grid_release', 7, 4),
  ]);
  assert.deepEqual(mapper.releaseAll(), []);
  assert.deepEqual(mapper.keydown(keyEvent('KeyC')), [
    tile('grid_press', 0, 0),
  ]);
});

const fnOn = { type: 'button_fn', pressed: true };
const fnOff = { type: 'button_fn', pressed: false };

test('AltGr takes back the fake left Control that Windows sends before it', () => {
  const mapper = createKeyboardMapper();
  assert.deepEqual(mapper.keydown(keyEvent('ControlLeft')), [fnOn]);
  assert.deepEqual(
    mapper.keydown(keyEvent('AltRight', { altGraph: true, key: 'AltGraph' })),
    [fnOff],
  );
  assert.deepEqual(mapper.keydown(keyEvent('KeyC')), [
    tile('grid_press', 0, 0),
  ]);
  assert.deepEqual(
    mapper.keydown(keyEvent('ControlLeft', { repeat: true })),
    [],
  );
  assert.deepEqual(
    mapper.keydown(
      keyEvent('AltRight', { altGraph: true, key: 'AltGraph', repeat: true }),
    ),
    [],
  );
  assert.deepEqual(
    mapper.keyup(keyEvent('ControlLeft', { altGraph: true })),
    [],
  );
  assert.deepEqual(mapper.keyup(keyEvent('AltRight')), []);
  assert.deepEqual(mapper.releaseAll(), [tile('grid_release', 0, 0)]);
});

test('a real left Control is Fn at once and releases cleanly', () => {
  const mapper = createKeyboardMapper();
  assert.deepEqual(mapper.keydown(keyEvent('ControlLeft')), [fnOn]);
  assert.deepEqual(mapper.keydown(keyEvent('KeyC')), [
    tile('grid_press', 0, 0),
  ]);
  assert.deepEqual(
    mapper.keydown(keyEvent('AltRight', { altGraph: true })),
    [],
  );
  assert.deepEqual(mapper.keyup(keyEvent('KeyC')), [
    tile('grid_release', 0, 0),
  ]);
  assert.deepEqual(mapper.keyup(keyEvent('ControlLeft')), [fnOff]);
  assert.deepEqual(mapper.releaseAll(), []);
});

test('right Alt without AltGraph keeps a real left Control held', () => {
  const mapper = createKeyboardMapper();
  assert.deepEqual(mapper.keydown(keyEvent('ControlLeft')), [fnOn]);
  assert.deepEqual(mapper.keydown(keyEvent('AltRight')), []);
  assert.deepEqual(mapper.keyup(keyEvent('ControlLeft')), [fnOff]);
});

test('real left Control with left Alt is Fn on a top-half tile', () => {
  const mapper = createKeyboardMapper();
  assert.deepEqual(mapper.keydown(keyEvent('ControlLeft')), [fnOn]);
  assert.deepEqual(mapper.keydown(keyEvent('AltLeft')), []);
  assert.deepEqual(mapper.keydown(keyEvent('KeyC')), [
    tile('grid_press', 0, 4),
  ]);
  assert.deepEqual(mapper.keyup(keyEvent('KeyC')), [
    tile('grid_release', 0, 4),
  ]);
  mapper.keyup(keyEvent('AltLeft'));
  assert.deepEqual(mapper.keyup(keyEvent('ControlLeft')), [fnOff]);
});
