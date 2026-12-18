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
