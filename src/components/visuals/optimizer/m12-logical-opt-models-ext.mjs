// Pure deterministic simulation models for Module 12 (Logical optimization, articles 11–14).

export function limitPushdownSim({
  operator = 'UNION ALL',
  limitK = 20,
  leftRowsK = 500,
  rightRowsK = 500,
} = {}) {
  const cases = {
    'PROJECTION': {
      canPush: true,
      pushedWorkK: limitK / 1000,
      unpushedWorkK: leftRowsK,
      rule: 'Limit(Project(x), k) → Project(Limit(x, k))',
      note: '1-to-1 row-preserving projection lets LIMIT push right through with zero wasted rows.',
    },
    'UNION ALL': {
      canPush: true,
      pushedWorkK: Number(((limitK * 2) / 1000).toFixed(3)),
      unpushedWorkK: leftRowsK + rightRowsK,
      rule: 'Limit(UnionAll(A, B), k) → Limit(UnionAll(Limit(A, k), Limit(B, k)), k)',
      note: 'Each branch emits at most k rows, while a top-level Limit(k) still caps the combined output.',
    },
    'LEFT JOIN': {
      canPush: false,
      pushedWorkK: leftRowsK,
      unpushedWorkK: leftRowsK,
      rule: 'Blocked unless right key is UNIQUE (1:1 or N:1)',
      note: 'If a left row can match multiple right rows, pushing LIMIT k to the left side is only safe if at most 1 match per left row is guaranteed—wait: even with duplicates, k left rows yield >= k output rows, so LEFT JOIN can push LIMIT k to left, EXCEPT when an outer WHERE filters post-join!',
    },
    'SORT (TOP-K)': {
      canPush: true,
      pushedWorkK: Number((leftRowsK * 0.15).toFixed(1)),
      unpushedWorkK: leftRowsK,
      rule: 'Limit(Sort(x), k) → TopKHeap(x, k)',
      note: 'Fuses Sort + Limit into an O(N log k) bounded heap instead of an O(N log N) full external sort.',
    },
  };
  const c = cases[operator] || cases['UNION ALL'];
  return {
    operator,
    limitK,
    canPush: c.canPush,
    rule: c.rule,
    note: c.note,
  };
}

export function eagerAggregationSim({
  factRowsM = 20,
  distinctGroupsK = 10,
  dimRowsK = 50,
  enabled = true,
} = {}) {
  const naiveJoinRowsM = factRowsM;
  const eagerJoinRowsM = Number((distinctGroupsK / 1000).toFixed(3));
  const speedup = Math.round(naiveJoinRowsM / Math.max(0.01, eagerJoinRowsM));
  const beneficial = distinctGroupsK < factRowsM * 500;
  return {
    enabled,
    naiveJoinRowsM,
    eagerJoinRowsM,
    beneficial,
    speedup: enabled && beneficial ? speedup : 1,
    note:
      !beneficial
        ? `High group cardinality (${distinctGroupsK}k) makes partial pre-aggregation barely shrink rows; better to aggregate after join.`
        : enabled
          ? `Pre-aggregating fact table collapses ${factRowsM}M rows into ${distinctGroupsK}k partial groups before joining ${dimRowsK}k dim rows (~${speedup}× smaller join input).`
          : `Without eager aggregation, all ${factRowsM}M fact rows flow through the join before collapsing to ${distinctGroupsK}k groups.`,
  };
}

export function ruleFixpointSim({
  scenario = 'converges',
  maxPasses = 8,
} = {}) {
  if (scenario === 'oscillate') {
    return {
      converged: false,
      passesUsed: maxPasses,
      trace: ['Pass 1: Rule A rewrites X → Y', 'Pass 2: Rule B rewrites Y → X', `Pass ${maxPasses}: Hit max_passes guard — aborted cycle!`],
      note: 'Two opposing rules undo each other forever unless ordered into separate batches or bounded by max_passes.',
    };
  }
  if (scenario === 'single-pass') {
    return {
      converged: true,
      passesUsed: 1,
      trace: ['Pass 1: SimplifyOuterJoin fires, but PushDownFilter already ran earlier in Pass 1 (missed opportunity!)'],
      note: 'Running only 1 pass misses newly unlocked optimizations when a later rule enables an earlier rule.',
    };
  }
  return {
    converged: true,
    passesUsed: 3,
    trace: [
      'Pass 1: SimplifyOuterJoin converts LEFT → INNER',
      'Pass 2: PushDownFilter pushes right predicate + PruneColumns trims scan',
      'Pass 3: Zero rules fire → fixpoint reached!',
    ],
    note: 'Fixpoint iteration naturally chains unlocked rules and terminates cleanly as soon as a full pass produces zero changes.',
  };
}

export function datafusionRuleSim({
  rule = 'eliminate-redundant-filter',
  inputPlan = 'Filter(TRUE, Projection(TableScan(orders)))',
} = {}) {
  const rules = {
    'eliminate-redundant-filter': {
      before: 'Filter(TRUE, Projection(TableScan(orders)))',
      after: 'Projection(TableScan(orders))',
      transformed: true,
      note: 'Matches LogicalPlan::Filter where predicate == lit(true) and returns Transformed::yes(filter.input).',
    },
    'rewrite-or-to-inlist': {
      before: "Filter(region = 'US' OR region = 'IN' OR region = 'DE', TableScan(orders))",
      after: "Filter(region IN ('US', 'IN', 'DE'), TableScan(orders))",
      transformed: true,
      note: 'Collapses repeated equality OR chains on the same column into a hash-lookup InList expression.',
    },
    'noop-guard': {
      before: 'Filter(amount > 100, TableScan(orders))',
      after: 'Filter(amount > 100, TableScan(orders))',
      transformed: false,
      note: 'Returns Transformed::no(plan) without cloning children when the pattern does not match.',
    },
  };
  return rules[rule] || rules['eliminate-redundant-filter'];
}
