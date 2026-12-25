import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const dir = '../../src/components/visuals/table-formats/';
const sizes = {
  gap: 0, tree: 0, history: 0, prune: 0, partitions: 0, schema: 0, deletes: 4, vectors: 5,
  updates: 4, races: 7, catalogs: 4, delta_log: 5, hudi_table: 7, compact: 3, layout: 4, native: 6,
};
const states = new Set(['read', 'kept', 'live', 'applies', 'won', 'new', 'rewritten', 'skipped', 'unchanged',
  'ignored', 'deleted', 'orphan', 'wrong', 'lost', 'expired']);
const labs = {};
for (const name of Object.keys(sizes)) labs[name] = (await import(`${dir}${name}-data.mjs`)).cases;

test('Every Module 18 lab case is complete', () => {
  for (const [name, cases] of Object.entries(labs)) {
    assert.ok(cases.length >= 3, name);
    if (sizes[name]) assert.equal(cases.length, sizes[name], name);
    assert.equal(new Set(cases.map(c => c.name)).size, cases.length, name);
    for (const c of cases) {
      assert.ok(c.note.trim() && c.trace.trim() && c.lanes.length, `${name}: ${c.name}`);
      for (const tile of c.lanes.flatMap(l => l.tiles)) {
        assert.ok(tile.name, `${name}: ${c.name}`);
        assert.ok(states.has(tile.state), `${name}: ${c.name}: ${tile.state}`);
      }
    }
  }
});

const recording = name =>
  readFileSync(new URL(`../../lab/crates/m18-table-formats/recordings/${name}.txt`, import.meta.url), 'utf8');
const article = slug =>
  readFileSync(new URL(`../../src/content/docs/table-formats/${slug}.mdx`, import.meta.url), 'utf8');

test('Numbers quoted in the articles match the recordings', () => {
  const quoted = [
    ['deletion-vectors', 'vectors', ['12,509', '20,160', '128,149', '131,232']],
    ['copy-on-write-vs-merge-on-read', 'updates', ['149,580,543', '51,816', '14,998,828', '50,913']],
    ['compaction-and-table-maintenance', 'compact', ['748,530', '327,595', '136,480', '137,694', '16,648']],
  ];
  for (const [slug, name, numbers] of quoted) {
    for (const n of numbers) {
      assert.ok(article(slug).includes(n), `${slug}: ${n}`);
      assert.ok(recording(name).includes(n), `${name}: ${n}`);
    }
  }
});

test('Recorded engines agree and refused reads stay refused', () => {
  assert.equal(recording('native').match(/DuckDB returns the same rows/g).length, 6);
  assert.match(recording('deletes'), /refuses: PyIceberg does not yet support equality deletes/);
  assert.match(recording('races'), /CommitFailedException/);
});
