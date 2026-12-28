import assert from 'node:assert/strict';
import test from 'node:test';
import { byName } from '../src/languages.ts';

test('languages are named in the one the interface has, and stand in its order', () => {
  assert.deepEqual(byName(['sv', 'de', 'zh-Hant', 'pt-BR'], 'en').map(([tag]) => tag), ['pt-BR', 'de', 'sv', 'zh-Hant']);
  assert.deepEqual(byName(['sv', 'de'], 'de'), [
    ['de', 'Deutsch'],
    ['sv', 'Schwedisch'],
  ]);
});
