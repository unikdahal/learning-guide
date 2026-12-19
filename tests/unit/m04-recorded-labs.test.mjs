// Module 04 labs replay recorded engine output. These tests check that the recorded data is complete
// and that the drawing helpers handle every recorded tree.
import test from 'node:test';
import assert from 'node:assert/strict';
import { parseSexpr, layoutTree, treeSvg } from '../../src/components/visuals/frontend/sexpr-tree.mjs';
import { parseCases, parsers } from '../../src/components/visuals/frontend/parse-trees-data.mjs';
import { planStageCases } from '../../src/components/visuals/frontend/plan-stages-data.mjs';
import { scopeCases, engines } from '../../src/components/visuals/frontend/scope-data.mjs';
import { coercionCases, coercionEngines } from '../../src/components/visuals/frontend/coercion-data.mjs';
import { traceCases, timingCases } from '../../src/components/visuals/frontend/catalog-trace-data.mjs';
import { subqueryCases } from '../../src/components/visuals/frontend/subquery-data.mjs';
import { frontendEngines } from '../../src/components/visuals/frontend/frontend-plans-data.mjs';
import { substraitCases } from '../../src/components/visuals/frontend/substrait-data.mjs';
import { explainEngines, explainQuery } from '../../src/components/visuals/frontend/explain-data.mjs';
import { miniFrontendCases } from '../../src/components/visuals/frontend/mini-frontend-data.mjs';

test('parseSexpr builds nested trees and rejects malformed input', () => {
  const t = parseSexpr('(+ 2 (* 3 4))');
  assert.equal(t.label, '+');
  assert.deepEqual(t.children.map((c) => c.label), ['2', '*']);
  assert.deepEqual(t.children[1].children.map((c) => c.label), ['3', '4']);
  assert.throws(() => parseSexpr('(+ 2 (* 3 4)'));
  assert.throws(() => parseSexpr('(+ 2 3) 4'));
});

test('layoutTree centres each parent over its children and spaces leaves evenly', () => {
  const { nodes, width, height } = layoutTree(parseSexpr('(power (- x) 2)'), { gap: 50, level: 40, pad: 20 });
  const byLabel = Object.fromEntries(nodes.map((n) => [n.label, n]));
  assert.equal(byLabel.x.x, 20);
  assert.equal(byLabel['2'].x, 70);
  assert.equal(byLabel['-'].x, 20);
  assert.equal(byLabel.power.x, (20 + 70) / 2);
  assert.equal(width, 90);
  assert.equal(height, 20 * 2 + 2 * 40);
});

test('every recorded parse tree renders, and the leaves match the operands in the tokens', () => {
  for (const c of parseCases) {
    for (const p of parsers) {
      const sexpr = c.trees[p.key];
      assert.ok(sexpr, `${c.expr} missing ${p.key}`);
      assert.match(treeSvg(sexpr, 'x'), /^<svg[^>]+role="img"/);
    }
    // PostgreSQL's tree uses the same operands the lexer saw (it may rename types, e.g. int → int4).
    const operands = c.tokens.filter((t) => t.startsWith('ident:') || t.startsWith('number:')).map((t) => t.split(':')[1]);
    const leaves = [];
    (function walk(n) { if (!n.children.length) leaves.push(n.label); n.children.forEach(walk); })(parseSexpr(c.trees.sqlparserGeneric));
    for (const op of operands) assert.ok(leaves.includes(op), `${c.expr}: ${op} not a leaf`);
  }
});

test('the - x ^ 2 case records three different trees and two different values', () => {
  const c = parseCases.find((x) => x.expr === '- x ^ 2');
  assert.equal(new Set(Object.values(c.trees)).size, 3);
  assert.equal(c.values.postgres, '4');
  assert.equal(c.values.sqlparserPg, '-4.0');
});

test('plan stages: every case has all three stages and the bound plan lists typed output columns', () => {
  assert.equal(planStageCases.length, 5);
  for (const c of planStageCases) {
    for (const k of ['ast', 'bound', 'optimized']) assert.ok(c[k].length > 0, `${c.title} ${k}`);
    assert.ok(c.bound.some((l) => l.startsWith('output columns:')), c.title);
  }
  const distinct = planStageCases.find((c) => c.title.endsWith('DISTINCT'));
  const groupBy = planStageCases.find((c) => c.title.endsWith('GROUP BY'));
  assert.deepEqual(distinct.optimized, groupBy.optimized);
});

test('scope cases record one answer per engine and exactly one binding scope unless the name fails', () => {
  for (const c of scopeCases) {
    assert.equal(c.results.length, engines.length, c.title);
    assert.equal(c.parts.length, 3);
    const hits = c.scopes.filter((s) => s.state === 'hit').length;
    assert.ok(hits <= 1, c.title);
  }
});

test('coercion cases record one answer per engine', () => {
  for (const c of coercionCases) assert.equal(c.results.length, coercionEngines.length, c.expr);
});

test('catalog trace: timings grow with distinct tables, not with references', () => {
  assert.equal(traceCases.find((c) => c.title.startsWith('CTE')).calls.length, 0);
  const one = timingCases[0].ms;
  const three = timingCases[2].ms;
  const repeated = timingCases[3].ms;
  assert.ok(three > 2.5 * one);
  assert.ok(Math.abs(repeated - one) < 5);
});

import { operatorCases } from '../../src/components/visuals/frontend/operator-schema-data.mjs';
import { inputsOf, sources, change } from '../../src/components/visuals/frontend/operator-schema-diff.mjs';
import { loweringPlan, loweringSql, loweringSteps } from '../../src/components/visuals/frontend/lowering-data.mjs';
import { simplifierCases } from '../../src/components/visuals/frontend/simplifier-data.mjs';

test('operator data: every node has a schema and the left join marks right columns nullable', () => {
  for (const c of operatorCases) {
    assert.equal(c.nodes[0].depth, 0, c.title);
    for (const n of c.nodes) assert.ok(n.fields.length > 0, `${c.title}: ${n.op}`);
  }
  const left = operatorCases.find((c) => c.title === 'Left join');
  const j = left.nodes.findIndex((n) => n.op.startsWith('Left Join'));
  const inputs = inputsOf(left.nodes, j);
  assert.equal(inputs.length, 2);
  const src = sources(left.nodes[j], inputs);
  const notes = left.nodes[j].fields.map((f, k) => change(f, src[k], true));
  // customers' columns unchanged; orders' id and customer_id flip to nullable; amount was already nullable.
  assert.deepEqual(notes, ['', '', '', 'now nullable', 'now nullable', '']);
});

test('operator diff: aggregate columns are new, projection renames are new, unchanged scans are blank', () => {
  const agg = operatorCases.find((c) => c.title === 'Aggregate');
  const a = agg.nodes.findIndex((n) => n.op.startsWith('Aggregate'));
  const src = sources(agg.nodes[a], inputsOf(agg.nodes, a));
  assert.deepEqual(agg.nodes[a].fields.map((f, k) => change(f, src[k], true)), ['', 'new', 'new']);
  const scan = agg.nodes.length - 1;
  assert.deepEqual(inputsOf(agg.nodes, scan), []);
});

test('operator diff: an alias renames the qualifier without changing columns; a projection keeps o.id nullable', () => {
  const left = operatorCases.find((c) => c.title === 'Left join');
  const alias = left.nodes.findIndex((n) => n.op === 'SubqueryAlias: c');
  const aliasSrc = sources(left.nodes[alias], inputsOf(left.nodes, alias));
  assert.ok(left.nodes[alias].fields.every((f, k) => change(f, aliasSrc[k], true) === ''));
  const projSrc = sources(left.nodes[0], inputsOf(left.nodes, 0));
  assert.deepEqual(left.nodes[0].fields.map((f, k) => change(f, projSrc[k], true)), ['', '', '']);
});

test('lowering steps cover every plan line exactly once and every clause appears in the SQL', () => {
  const lines = loweringSteps.flatMap((s) => s.lines).sort((a, b) => a - b);
  assert.deepEqual(lines, loweringPlan.map((_, i) => i));
  for (const s of loweringSteps) assert.ok(loweringSql.includes(s.clause), s.clause);
});

test('simplifier cases record both engines', () => {
  for (const c of simplifierCases) {
    assert.ok(c.datafusion && c.postgres && c.why, c.expr);
  }
  const n0 = simplifierCases.find((c) => c.expr === 'n * 0');
  const a0 = simplifierCases.find((c) => c.expr === 'a * 0');
  assert.equal(n0.datafusion, 'Int64(0)');
  assert.notEqual(a0.datafusion, 'Int64(0)');
});

test('subquery cases record plans and answers from all three engines', () => {
  assert.equal(subqueryCases.length, 11);
  for (const c of subqueryCases) {
    assert.ok(c.bound.length && c.optimized.length, c.title);
    for (const k of ['datafusion', 'postgres', 'postgresResult', 'duckdb']) assert.ok(c[k], `${c.title}: ${k}`);
  }
  const byTitle = Object.fromEntries(subqueryCases.map((c) => [c.title, c]));
  assert.ok(byTitle['Correlated EXISTS'].bound.some((l) => l.includes('outer_ref(')));
  assert.ok(byTitle['Correlated EXISTS'].optimized.some((l) => l.includes('LeftSemi Join')));
  assert.ok(byTitle['NOT EXISTS'].optimized.some((l) => l.includes('LeftAnti Join')));
  // NOT IN must be null-aware: one NULL in the subquery removes every row.
  assert.ok(byTitle['NOT IN, a NULL in the subquery'].optimized.some((l) => l.includes('null_aware')));
  assert.equal(byTitle['NOT IN, a NULL in the subquery'].datafusion, '(no rows)');
  // The COUNT bug: customers without orders get 0, not NULL.
  assert.ok(byTitle['Correlated scalar aggregate (count)'].datafusion.includes('Cy, 0'));
  assert.ok(byTitle['EXISTS inside OR'].optimized.some((l) => l.includes('LeftMark Join')));
});

test('frontend plan cases have both front ends at both stages for every engine', () => {
  assert.deepEqual(frontendEngines.map((e) => e.engine.split(' ')[0]), ['DataFusion', 'Spark', 'Polars']);
  for (const e of frontendEngines) {
    for (const k of ['sqlFirst', 'apiFirst', 'sqlOpt', 'apiOpt']) assert.ok(e[k].length > 0, `${e.engine}: ${k}`);
    assert.ok(e.first && e.verdict, e.engine);
  }
});

test('substrait cases record a size, a round trip and an Acero outcome', () => {
  assert.equal(substraitCases.length, 9);
  for (const c of substraitCases) {
    assert.ok(c.bytes > 100 && c.bytes < 300, c.title);
    assert.ok(c.sql && c.rels.length && c.roundtrip && c.acero, c.title);
  }
  const limit = substraitCases.find((c) => c.title === 'Sort and limit');
  assert.ok(limit.acero.startsWith('DIFFERENT'), 'the silent LIMIT 0 result is the point of this case');
});

test('explain recordings: every engine has a before and after mode, and every note points at a real line', () => {
  assert.ok(explainQuery.includes('LIMIT 3'));
  assert.equal(explainEngines.length, 4);
  for (const e of explainEngines) {
    assert.equal(e.modes.length, 2, e.engine);
    assert.deepEqual(e.modes.map((m) => m.ran), [false, true], e.engine);
    for (const m of e.modes) {
      const lines = m.text.split('\n');
      assert.ok(m.notes.length >= 4, `${e.engine} ${m.label}`);
      const at = m.notes.map((n) => n.line);
      assert.deepEqual(at, [...at].sort((a, b) => a - b), 'notes are numbered top to bottom');
      assert.equal(new Set(at).size, at.length, 'one note per line');
      for (const n of m.notes) assert.ok(n.line >= 0 && n.line < lines.length && lines[n.line].trim(), n.text);
    }
  }
  const df = explainEngines.find((e) => e.engine.startsWith('DataFusion'));
  assert.ok(df.modes[0].text.includes('DynamicFilter [ empty ]'));
  assert.ok(!df.modes[1].text.includes('DynamicFilter [ empty ]'), 'ANALYZE shows the filter filled in');
  const pg = explainEngines.find((e) => e.engine.startsWith('PostgreSQL'));
  assert.ok(pg.modes[1].text.includes('rows=166667 loops=3'));
});

test('mini front end cases: five plans, ten errors, every one compared with DataFusion', () => {
  assert.equal(miniFrontendCases.length, 15);
  assert.equal(miniFrontendCases.filter((c) => c.plan).length, 5);
  for (const c of miniFrontendCases) {
    assert.ok(c.note, c.title);
    assert.ok((c.plan && c.schema) || c.error, c.title);
    assert.ok(c.dfPlan || c.dfError, c.title);
    if (c.plan) assert.ok(c.dfPlan, `${c.title}: DataFusion should plan what this front end plans`);
  }
  const first = miniFrontendCases[0];
  assert.deepEqual(first.plan.map((l) => l.trim().split(':')[0]),
    ['Limit', 'Sort', 'Projection', 'Aggregate', 'Filter', 'Inner Join', 'TableScan', 'TableScan']);
  const strict = miniFrontendCases.find((c) => c.title === 'Comparing text with a number');
  assert.ok(strict.error && strict.dfPlan.some((l) => l.includes('CAST(customers.region AS Int64)')));
});
