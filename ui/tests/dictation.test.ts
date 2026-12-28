import assert from 'node:assert/strict';
import { test } from 'node:test';
import { bars, tapered } from '../src/dictation/wave.ts';

test('a loud voice fills the middle and tapers to both ends', () => {
  const all = bars(Array(21).fill(1), null);
  assert.equal(all.length, 21);
  assert.equal(all[10].height, 28);
  assert.equal(all[10].opacity, 1);
  assert.ok(Math.abs(all[0].height - 8) < 1e-9 && Math.abs(all[0].opacity - 0.4) < 1e-9);
  all.forEach((b, i) => assert.deepEqual(b, all[20 - i]));
  assert.equal(tapered(0, 10), 0);
});
test('silence is a row of dots', () => assert.ok(bars([], null).every((b) => b.height === 3)));
test('the light runs from before the first bar to past the last', () => {
  const at = (p: number) => bars([], p);
  assert.ok(at(0).every((b) => b.height === 3) && at(0.999).slice(0, 15).every((b) => b.height === 3));
  assert.equal(at(0.5)[10].height, 12);
});
