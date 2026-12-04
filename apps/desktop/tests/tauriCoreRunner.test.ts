import assert from 'node:assert/strict';
import test from 'node:test';
import { normalizeRuntimeBatch } from '../src/runtime/runner/tauriCoreRunner';

test('normalizes valid and malformed listen and dispatch payloads through the same batch boundary', () => {
  const messages = [{ type: 'opaque', value: 2 }];

  assert.deepEqual(normalizeRuntimeBatch({ seq: '21', messages }), {
    seq: 21,
    messages,
  });
  assert.deepEqual(normalizeRuntimeBatch(undefined), {
    seq: 0,
    messages: [],
  });
});

test('normalizes invalid batch sequences to zero', () => {
  const invalidSequences: unknown[] = [
    'not-a-number',
    -1,
    1.5,
    Infinity,
    NaN,
    Number.MAX_SAFE_INTEGER + 1,
  ];

  for (const seq of invalidSequences) {
    assert.equal(normalizeRuntimeBatch({ seq, messages: [] }).seq, 0);
  }
});

test('preserves valid nonnegative safe integer batch sequences', () => {
  assert.equal(
    normalizeRuntimeBatch({ seq: Number.MAX_SAFE_INTEGER, messages: [] }).seq,
    Number.MAX_SAFE_INTEGER,
  );
  assert.equal(normalizeRuntimeBatch({ seq: '42', messages: [] }).seq, 42);
});
