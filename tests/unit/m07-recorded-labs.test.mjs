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

import { cases as path } from '../../src/components/visuals/scans/scan-path-data.mjs';

test('Scan boundaries vary while all ten rows and the Parquet layout survive', () => {
  complete(path, 4);
  for (const c of path) {
    assert.equal(c.result, path[0].result);
    assert.match(c.result, /\| 10 +\| 1 +\| Rome/);
    assert.match(c.full, /Metadata: \[907, 2290\) = 1383 bytes/);
    assert.match(c.full, /Page indexes: \[533, 907\)/);
    assert.match(c.physical, /file_type=parquet/);
    for (const [, sizes] of c.full.matchAll(/^(?:Returned:|.*rows (?:PyArrow|DuckDB .*?)) \[([\d, ]+)\]/gm)) {
      assert.equal(sizes.split(', ').reduce((a, n) => a + Number(n), 0), 10);
    }
  }
  assert.match(path[0].full, /Returned: \[3, 1, 3, 1, 2\]/);
  assert.match(path[2].full, /PyArrow \[6, 4\]/);
  assert.match(path[3].full, /DuckDB relation \[4, 4, 2\]\n16 rows DuckDB DB-API \[10\]/);
});

import { cases as columns } from '../../src/components/visuals/scans/columns-data.mjs';

test('Projection bytes follow distinct inputs, including filter-only columns', () => {
  complete(columns, 7);
  const [all, id, twice, hidden, rows, present, constant] = columns;
  const bytes = c => Number(c.full.match(/bytes_scanned: (\d+)/)[1]);
  assert.equal(bytes(all), 184 + 177 + 168);
  assert.equal(bytes(id), 184);
  assert.equal(bytes(twice), 184 + 168);
  assert.match(twice.result, /city \| id \| destination/);
  assert.match(twice.after, /projection=\[id, city\]/);
  assert.equal(bytes(hidden), 184 + 177);
  assert.match(hidden.after, /projection=\[id, units\]/);
  assert.match(hidden.full, /Result rows: 6/);
  assert.match(rows.physical, /10 as n.*\n +PlaceholderRowExec/);
  assert.match(present.physical, /8 as n.*\n +PlaceholderRowExec/);
  assert.match(present.after, /projection=\[units\]/);
  assert.equal(bytes(constant), 0);
  assert.match(constant.full, /Result rows: 10/);
});

import { cases as predicates } from '../../src/components/visuals/scans/predicates-data.mjs';

test('Group pruning survives disabled reader filtering and OR needs all groups', () => {
  complete(predicates, 6);
  const [off, on, gap, missing, both, either] = predicates;
  assert.equal(off.result, on.result);
  assert.equal(off.after, on.after);
  for (const c of [off, on]) {
    assert.match(c.full, /bytes_scanned: 238/);
    assert.match(c.full, /Sorted IDs: \[5, 8, 9\]/);
    assert.match(c.full, /row_groups_pruned_statistics: 3 total → 2 matched/);
  }
  assert.match(off.physical, /FilterExec/);
  assert.match(off.full, /output_rows: 6/);
  assert.doesNotMatch(on.physical, /FilterExec/);
  assert.match(on.full, /output_rows: 3/);
  assert.match(gap.full, /pushdown_rows_pruned: 6/);
  assert.match(gap.full, /Sorted IDs: \[\]/);
  assert.match(missing.full, /Sorted IDs: \[2, 7\]/);
  assert.match(both.physical, /id@0 % 2 = 0, pruning_predicate=units/);
  assert.match(both.full, /Sorted IDs: \[8\]/);
  assert.doesNotMatch(either.physical, /pruning_predicate/);
  assert.match(either.full, /Sorted IDs: \[2, 4, 5, 6, 8, 9, 10\]/);
});

import { cases as bounds } from '../../src/components/visuals/scans/bounds-data.mjs';

test('Missing bounds, missing values and inclusive endpoints have distinct consequences', () => {
  complete(bounds, 7);
  const groups = ['1', '0, 1, 2, 3', '0, 1, 2, 3', '0', '0, 1', '3', '0, 1, 2, 3'];
  bounds.forEach((c, i) => {
    assert.ok(c.full.includes('PyArrow groups [' + groups[i] + ']'));
    assert.ok(c.full.includes('4 total → ' + groups[i].split(',').length + ' matched'));
    assert.ok(c.full.includes('bytes_scanned: ' + [73, 260, 257, 73, 146, 38, 260][i]));
    assert.ok(c.full.includes('Result rows: ' + [1, 1, 1, 4, 5, 4, 4][i]));
    if (i < 3) assert.match(c.result, /\| 6 +\|/);
  });
  assert.match(bounds[0].full, /min=None max=None nulls=Some\(4\)/);
  assert.equal(bounds[2].full.match(/no statistics/g).length, 4);
  assert.match(bounds[2].physical, /pruning_predicate=blind/);
  assert.match(bounds[4].full, /2 matched -> 1 fully matched/);
});

import { cases as bloom } from '../../src/components/visuals/scans/bloom-data.mjs';

test('Distinguish ordinary Bloom false positives from the recorded 56.0.0 signed-zero discrepancy', () => {
  complete(bloom, 6);
  const [off, absent, collision, present, zeroOff, zeroOn] = bloom;
  assert.equal(off.result, absent.result);
  assert.match(off.full, /output_rows: 96/);
  assert.match(absent.full, /row_groups_pruned_bloom_filter: 3 total → 0 matched/);
  assert.match(absent.full, /3007 keys, 346 positives in 9021 checks/);
  assert.match(collision.full, /SKU maybes: \[true, false, false\]\nStored copies: 0/);
  assert.match(present.result, /1501/);
  for (const c of [collision, present]) assert.match(c.full, /bytes_scanned: 416/);
  assert.equal(zeroOff.sql, zeroOn.sql);
  assert.match(zeroOff.full, /Result rows: 3/);
  assert.match(zeroOn.full, /Result rows: 0/);
  assert.equal(zeroOn.full.match(/-0.0=true \+0.0=false/g).length, 3);
});

import { cases as shops } from '../../src/components/visuals/scans/shops-data.mjs';

test('Partition paths expose a padded integer equality discrepancy in the 56.0.0 recording', () => {
  complete(shops, 7);
  const [all, equal, range, second, both, either, absent] = shops;
  assert.match(all.result, /\| 1 +\| 1 +\|/);
  assert.doesNotMatch(equal.physical, /shop=01/);
  assert.match(range.physical, /shop=01/);
  assert.match(equal.full, /Result rows: 3/);
  assert.match(range.full, /Result rows: 4/);
  assert.match(second.full, /Result rows: 6/);
  assert.match(both.after, /full_filters=.*shop.*partial_filters=.*units/);
  assert.match(both.full, /Result rows: 3/);
  assert.equal(either.full.match(/Planned:/g).length, 3);
  assert.match(either.full, /Result rows: 8/);
  assert.match(absent.physical, /EmptyExec/);
});

import { cases as notes } from '../../src/components/visuals/scans/defer-data.mjs';

test('Eight tags can require one, two or eight note pages', () => {
  complete(notes, 7);
  notes.forEach((c, i) => {
    const pages = [8, 1, 8, 2, 1, 0, 8][i];
    assert.ok(c.full.includes('bytes_scanned: ' + (8352 + pages * 33302)));
    assert.match(c.full, /"note" chunk: 266416 bytes/);
    if (i < 6) assert.equal(c.full.match(/: 33302 bytes/g).length, 8);
    if (i !== 5) assert.match(c.full, /Result rows: 8/);
  });
  for (const i of [1, 4, 6]) assert.equal(notes[0].result, notes[i].result);
  assert.match(notes[0].physical, /FilterExec/);
  assert.doesNotMatch(notes[1].physical, /FilterExec/);
  assert.match(notes[2].result, /0896/);
  assert.match(notes[3].result, /0127 .*\n.*0128/);
  assert.match(notes[5].full, /pushdown_rows_pruned: 1024/);
  assert.match(notes[6].full, /No note offset index/);
});

import { cases as branches } from '../../src/components/visuals/scans/branches-data.mjs';

test('Equal population can reverse the measured ranking when flag order changes', () => {
  complete(branches, 5);
  for (const [i, c] of branches.entries()) {
    const [conditional, predicated] = [...c.full.matchAll(/median: (\d+) ns/g)].map(m => Number(m[1]));
    assert.ok(conditional && predicated);
    assert.equal(conditional < predicated, [true, true, false, true, false][i]);
    assert.match(c.physical, /FilterExec/);
    if (i < 3) assert.match(c.full, /4194304 flags, 2097152 matches/);
  }
  assert.match(branches[1].full, /0, 0, 0 \(flag 0\)\n0, 1, 1 \(flag 1\)/);
});

import { cases as masks } from '../../src/components/visuals/scans/masks-data.mjs';

test('Sliced Boolean predicates pack the same positions as the filtered SQL IDs', () => {
  complete(masks, 5);
  for (const c of masks) {
    assert.match(c.full, /Flag offset: 3 bits/);
    const positions = JSON.parse(c.full.match(/Positions: (.*)/)[1]);
    const bytes = JSON.parse(c.full.match(/Packed bytes: (.*)/)[1]);
    const bits = [...c.full.match(/Predicate: (.*)/)[1]];
    assert.deepEqual(positions, bits.flatMap((v, i) => v === 'T' ? [i] : []));
    assert.deepEqual(positions, bits.flatMap((_, i) => bytes[i >> 3] & (1 << (i % 8)) ? [i] : []));
    assert.deepEqual(positions.map(i => i + 100), [...c.result.matchAll(/\| (\d+) /g)].map(m => Number(m[1])));
    assert.ok(c.full.includes('Index bytes: ' + positions.length * 4));
  }
  assert.match(masks[0].full, /Packed bytes: \[137, 2\]/);
  assert.match(masks[3].physical, /IS DISTINCT FROM false/);
  assert.match(masks[4].full, /Predicate: F\?FFF\?FF\?F/);
});

import { cases as ahead } from '../../src/components/visuals/scans/ahead-data.mjs';

test('Scan groups and observed PyArrow read overlap are distinct measurements', () => {
  complete(ahead, 5);
  for (const [i, c] of ahead.entries()) {
    assert.equal(c.result, ahead[0].result);
    assert.ok(c.physical.includes('file_groups={' + [1, 2, 3, 6, 3][i] + ' group'));
    assert.ok(c.full.includes('bytes_scanned: ' + (i === 4 ? 492 : 0)));
    if (i === 4) continue;
    let active = 0, peak = 0, calls = 0;
    for (const [, action, count] of c.full.matchAll(/^(start|end) batch\d active (\d+)$/gm)) {
      active += action === 'start' ? 1 : -1;
      if (action === 'start') calls++;
      assert.equal(active, Number(count));
      peak = Math.max(peak, active);
    }
    assert.equal(active, 0);
    assert.equal(calls, 12);
    assert.equal(peak, [1, 2, 4, 6][i]);
    assert.ok(c.full.includes('Peak outstanding reads: ' + peak));
  }
});

import { cases as ranges } from '../../src/components/visuals/scans/ranges-data.mjs';

test('Coalesced reads cover six wanted chunks at the inclusive gap threshold', () => {
  complete(ranges, 6);
  for (const [i, c] of ranges.entries()) {
    assert.equal(c.result, ranges[0].result);
    const [rust, arrow] = c.full.split('PyArrow ');
    const intervals = (s, name) => [...s.matchAll(/(Read|Want) \[(\d+), (\d+)\)/g)]
      .filter(m => m[1] === name).map(m => [+m[2], +m[3]]);
    const reads = intervals(rust, 'Read');
    const want = intervals(rust, 'Want');
    assert.equal(want.length, 6);
    assert.equal(reads.length, [4, 4, 2, 2, 1, 1][i]);
    assert.equal(reads.reduce((sum, [a,b]) => sum + b - a, 0), [352,352,464,464,529,529][i]);
    for (const [a,b] of want) assert.ok(reads.some(([lo,hi]) => lo <= a && hi >= b));
    assert.match(rust, /bytes_scanned: 352/);
    const other = intervals(arrow, 'Read').slice(1);
    if (i < 5) assert.deepEqual(other.sort(), reads.sort());
    else assert.equal(other.length, 3);
  }
});

import { cases as reuse } from '../../src/components/visuals/scans/reuse-data.mjs';

test('A preserved mtime and size hide a replacement from the original 56.0.0 session', () => {
  complete(reuse, 6);
  const [first, repeat, absent, replaced, fresh, changed] = reuse;
  assert.equal(first.result, repeat.result);
  assert.match(repeat.full, /Hits before query: 2\nHits after query: 3/);
  for (const c of [first, repeat, fresh, changed]) assert.match(c.full, /bytes_scanned: 50/);
  for (const c of reuse) assert.match(c.full, /File size: 474 bytes/);
  assert.equal(absent.result, replaced.result);
  assert.match(replaced.full, /Result rows: 0/);
  for (const c of [replaced, fresh, changed]) {
    assert.equal(c.sql, absent.sql);
    assert.match(c.full, /Direct IDs: \[3, 4\]/);
  }
  assert.match(fresh.result, /\| 3 +\|/);
  assert.equal(changed.result, fresh.result);
  assert.match(changed.full, /Modified: \+60 s/);
});

import { cases as stops } from '../../src/components/visuals/scans/stop-data.mjs';

test('Unordered limits can substitute a fully matching group, ordered limits require the right rows', () => {
  complete(stops, 8);
  const [all, two, offset, parent, reader, ordered, largest, zero] = stops;
  assert.match(all.full, /output_rows: 10/);
  assert.match(two.physical, /limit=2/);
  assert.match(offset.physical, /GlobalLimitExec: skip=4, fetch=2\n.*limit=6/);
  assert.match(offset.full, /output_rows: 6/);
  assert.equal(parent.sql, reader.sql);
  assert.match(parent.physical, /FilterExec: id@0 >= 3, fetch=2/);
  assert.match(parent.result, /\| 3 +\|\n\| 4 +\|/);
  assert.match(reader.result, /\| 5 +\|\n\| 6 +\|/);
  assert.match(reader.full, /3 matched -> 2 fully matched/);
  assert.match(reader.full, /limit_pruned_row_groups: 2 total/);
  assert.equal(parent.result, ordered.result);
  assert.match(ordered.physical, /TopK\(fetch=2\)/);
  assert.match(largest.full, /row_groups_pruned_dynamic_filter: 1/);
  assert.match(largest.result, /\| 8 +\| 9 +\|\n\| 9 +\| 9 +\|/);
  assert.match(zero.physical, /EmptyExec/);
  assert.doesNotMatch(zero.full, /bytes_scanned/);
});

import { cases as scanner } from '../../src/components/visuals/scans/scanner-data.mjs';

test('The recorded scanner agrees with SQL across projection, group and page selections', () => {
  complete(scanner, 7);
  for (const [i,c] of scanner.entries()) {
    const candidates = [262144,262144,32768,2048,4096,2048,262144][i];
    assert.ok(c.full.includes('Candidate rows: ' + candidates + '\n'));
    assert.match(c.full, /Median ns: [1-9]\d*/);
    assert.match(c.full, /Reader bytes: [1-9]\d*/);
    const [, count, sum] = c.result.match(/\| (\d+) +\| (\d+) +\|/);
    assert.ok(c.full.includes('Matched rows: ' + count + '\nID sum: ' + sum + '\n'));
    if (i < 4) assert.equal(c.result, scanner[0].result);
  }
  assert.match(scanner[3].full, /Groups: \[2\]/);
  assert.match(scanner[4].full, /65535, 65537/);
  assert.match(scanner[5].full, /Verified IDs: \[\]/);
  assert.match(scanner[6].full, /Matched rows: 262080/);
});
