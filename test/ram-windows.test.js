'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const { windowsSample } = require('../scripts/ram-windows');
const row = (ProcessId, ParentProcessId, Started, mib) =>
  ({ ProcessId, ParentProcessId, Started, WorkingSetSize: String(mib * 1048576) });
const tree = [row(1,0,20,22), row(2,1,22,90), row(3,2,25,40), row(4,2,28,14.25)];

test('Windows soma só o MultiChat e seus descendentes, mesmo fora de ordem', () => {
  const rows = [...tree, row(5,1,10,600), row(6,5,40,33), row(7,0,11,200)];
  assert.deepEqual(windowsSample(1, rows.reverse()), [4, '166.25', '22.00']);
});
test('Windows rejeita uma leitura parcial ou inválida em vez de informar uma queda de memória', () => {
  assert.throws(() => windowsSample(10, tree), /working set/);
  assert.throws(() => windowsSample(1, tree.slice(0,2)), /incomplete/);
  assert.throws(() => windowsSample(1, [...tree, row(5,1,33,NaN)]), /working set/);
});
