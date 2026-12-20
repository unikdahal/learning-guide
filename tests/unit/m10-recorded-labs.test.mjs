import test from 'node:test';
import assert from 'node:assert/strict';

function complete(cases, size) {
  assert.equal(cases.length, size);
  assert.equal(new Set(cases.map(c => c.name)).size, size);
  for (const c of cases) {
    for (const key of ['name', 'sql', 'before', 'after', 'physical', 'full', 'result']) {
      assert.ok(c[key].trim(), c.name + ' ' + key);
    }
  }
}

import { cases as dispatch } from '../../src/components/visuals/sorting/dispatch-data.mjs';

test('Explicit NULL placement reconciles three queues and constant keys drop out', () => {
  complete(dispatch, 6);
  const [asc, desc, explicit, reverse, hidden, fixed] = dispatch;
  assert.match(asc.full, /DataFusion: 16 27 33 41 12 50\nDuckDB: 16 27 33 41 12 50\nSpark: 12 50 16 27 33 41/);
  assert.match(desc.full, /DataFusion: 12 50 27 33 41 16\nDuckDB: 27 33 41 16 12 50\nSpark: 27 33 41 16 12 50/);
  for (const c of [explicit, reverse, hidden, fixed]) {
    assert.equal(new Set(c.full.split('\n').map(row => row.split(': ')[1])).size, 1);
  }
  assert.match(explicit.full, /33 41 27 16 12 50/);
  assert.match(reverse.full, /41 33 27 16 12 50/);
  assert.equal(hidden.full, explicit.full);
  assert.match(hidden.physical, /ProjectionExec: expr=\[job@0 as job\]\n +SortExec: expr=\[priority/);
  assert.match(fixed.after, /Sort: jobs.priority/);
  assert.match(fixed.physical, /SortExec: expr=\[due@2 ASC NULLS LAST, job@0 ASC NULLS LAST\]/);
});

import { cases as digits } from '../../src/components/visuals/sorting/digits-data.mjs';

test('Stable byte passes preserve ties and sort the full signed range', () => {
  complete(digits, 5);
  for (const c of digits) {
    const passes = [...c.full.matchAll(/^Byte (\d): (.+)$/gm)];
    assert.equal(passes.length, 4);
    const input = c.full.split('\n')[0].slice(7).split(' ').map(Number);
    assert.deepEqual(passes[3][2].split(' ').map(Number), input.sort((a, b) => a - b));
    assert.match(c.full, /Both sorts match SQL/);
    if (c.name !== 'Bounds') assert.equal(c.full.match(/\| [48] \| \d+ \| \d+/g).length, 2);
  }
  assert.match(digits[0].full, /Byte 0: 0 256 -256 257 1 -1/);
  assert.match(digits[4].full, /Byte 3: -2147483648 -1 0 1 2147483647/);
});

import { cases as keys } from '../../src/components/visuals/sorting/keys-data.mjs';

test('Both byte formats reproduce SQL order across a prefix and independent NULL policies', () => {
  complete(keys, 3);
  for (const [index, c] of keys.entries()) {
    const [arrow, duck] = c.full.split('DuckDB: id | key');
    const ids = [...c.result.matchAll(/^\| (\d)/gm)].map(m => m[1]).join('');
    assert.equal(ids, ['825741936', '289147536', '283914756'][index]);
    for (const report of [arrow, duck]) {
      const entries = [...report.matchAll(/^(\d) \| (.+)$/gm)];
      assert.equal(entries.map(m => m[1]).join(''), ids);
      const bytes = entries.map(m => m[2].replace(' | ', ''));
      assert.deepEqual(bytes, [...bytes].sort());
    }
  }
  assert.match(keys[0].full, /02616263646566676808\n1 .*026162636465666768FF58/);
  assert.match(keys[1].full, /3 \| 0180000000 \| FF/);
  assert.match(keys[2].full, /3 \| 0180000000 \| 00/);
});

import { cases as spill } from '../../src/components/visuals/sorting/spill-data.mjs';

test('A fixed SortExec spills the entire input even at the two-file boundary', () => {
  complete(spill, 4);
  assert.equal(new Set(spill.map(c => c.physical)).size, 1);
  assert.equal(new Set(spill.map(c => c.result)).size, 1);
  assert.match(spill[0].result, /1048575 \| 65535\nVerified 1048576 rows/);
  for (const [i, c] of spill.entries()) {
    assert.match(c.physical, /SortExec: expr=\[slot@0 ASC NULLS LAST\]/);
    assert.equal(Number(c.full.match(/Spills: (\d+)/)[1]), [0, 2, 6, 8][i]);
    assert.match(c.full, i ? /Spilled rows: 1048576/ : /Spilled rows: 0/);
    assert.match(c.full, i < 2 ? /system.peak_temp_dir_size 0/ : /failed to pin block/);
  }
});

import { cases as tournament } from '../../src/components/visuals/sorting/tournament-data.mjs';

test('Only a winning path changes and tie handling depends on the key', () => {
  complete(tournament, 4);
  for (const c of tournament) {
    assert.match(c.physical, /SortPreservingMergeExec:.*\n  SortExec: .*preserve_partitioning=\[true\]/);
    const output = [...c.result.matchAll(/^\| (\d) +\| (\d)/gm)];
    const tree = [...c.full.matchAll(/^(\d) \| (\d) \|/gm)];
    assert.deepEqual(output.map(m => m[1]), tree.map(m => m[1]));
    assert.deepEqual(output.map(m => +m[2]), JSON.parse(c.full.match(/Default: (.+)/)[1]));
    assert.deepEqual(tree.map(m => +m[2]), JSON.parse(c.full.match(/Input order: (.+)/)[1]));
    assert.equal(+c.full.match(/exhaustion: (\d+)/)[1], 3 + 2 * output.length);
  }
  assert.match(tournament[0].full, /1 \| 0 \| 2 1 3\n2 \| 2 \| 1 0 3/);
  assert.match(tournament[1].full, /Default: \[0, 2, 0, 2, 0, 1, 3, 1\]/);
  assert.match(tournament[2].full, /Default: \[0, 0, 0, 1, 1, 2, 2, 3\]/);
  assert.match(tournament[3].full, /Lane 1: \[\]/);
});

import { cases as bids } from '../../src/components/visuals/sorting/bids-data.mjs';

test('Top-K uses the full key, retains the offset and differs at the DuckDB cutoff', () => {
  complete(bids, 5);
  for (const c of bids) {
    const k = c.full.match(/^Keep (\d+)/)[1];
    assert.ok(c.physical.includes('TopK(fetch=' + k + ')'));
    const ids = [...c.result.matchAll(/^\| \d+ +\| (\d)/gm)].map(m => +m[1]);
    assert.deepEqual(ids, JSON.parse(c.full.match(/Returned IDs: (.+)/)[1]));
  }
  assert.match(bids[0].full, /\(60,2\) \| replace \| 9\n\(60,8\) \| replace \| 8/);
  assert.match(bids[1].physical, /GlobalLimitExec: skip=2, fetch=3\n  SortExec: TopK\(fetch=5\)/);
  assert.match(bids[1].full, /Returned IDs: \[8, 9, 3\]/);
  for (const c of bids.slice(2)) assert.equal(c.result, bids[2].result);
  assert.match(bids[3].full, /Top: 5000/);
  assert.match(bids[4].full, /Limit: 5001/);
  assert.doesNotMatch(bids[4].full, /Top N/);
});

import { cases as frontier } from '../../src/components/visuals/sorting/frontier-data.mjs';

test('Statistics reorder Late, while Spread needs three groups for the same three scores', () => {
  complete(frontier, 4);
  assert.equal(new Set(frontier.map(c => c.result)).size, 1);
  assert.match(frontier[0].result, /262143 .*\n.*262142 .*\n.*262141/);
  assert.doesNotMatch(frontier[0].physical, /DynamicFilter/);
  assert.match(frontier[1].full, /row_groups_scanned 4\nrows_scanned 8192[\s\S]+read_ahead_depth=0[\s\S]+row_groups_scanned 1\nrows_scanned 8192/);
  for (const [i, c] of frontier.entries()) {
    const skipped = [0, 31, 31, 29][i];
    assert.ok(c.full.includes('row_groups_pruned_dynamic_filter: ' + skipped));
    assert.ok(c.full.includes('Scan rows: ' + (32 - skipped) * 8192));
    if (i) {
      assert.match(c.physical, /DynamicFilter .*sort_order_for_reorder=.*reverse_row_groups=true.*dynamic_rg_pruning=eligible/);
      assert.ok(c.full.includes('rows_scanned ' + (i === 1 ? 8192 : 262144)));
    }
  }
});
