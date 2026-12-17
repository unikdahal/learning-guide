// Pure deterministic simulation models for Module 12 (Logical optimization, articles 1–10).

export function optimizerPlanGap({
  tableAMRows = 10,
  tableBMRows = 5,
  selectivityPct = 2,
  planChoice = 'optimized',
} = {}) {
  const sel = selectivityPct / 100;
  if (planChoice === 'naive') {
    const joinBuildM = tableBMRows;
    const joinProbeM = tableAMRows;
    const postJoinRowsM = Number((tableAMRows * 0.5).toFixed(2));
    const finalRowsM = Number((postJoinRowsM * sel).toFixed(3));
    const workUnits = Math.round((joinBuildM + joinProbeM + postJoinRowsM) * 100);
    return {
      plan: 'Naive (Join → Filter)',
      joinBuildM,
      joinProbeM,
      finalRowsM,
      workUnits,
      speedup: 1,
      note: `Joins all ${tableAMRows}M × ${tableBMRows}M rows before discarding ${100 - selectivityPct}% in a late Filter.`,
    };
  }
  const joinBuildM = Number((tableBMRows * sel).toFixed(2));
  const joinProbeM = Number((tableAMRows * sel).toFixed(2));
  const finalRowsM = Number((tableAMRows * 0.5 * sel).toFixed(3));
  const naiveWork = Math.round((tableBMRows + tableAMRows + tableAMRows * 0.5) * 100);
  const workUnits = Math.max(1, Math.round((joinBuildM + joinProbeM + finalRowsM) * 100));
  const speedup = Number((naiveWork / workUnits).toFixed(1));
  return {
    plan: 'Optimized (Filter Pushdown → Join)',
    joinBuildM,
    joinProbeM,
    finalRowsM,
    workUnits,
    speedup,
    note: `Pushes ${selectivityPct}% filter below the join — ~${speedup}× less join work and build-side RAM.`,
  };
}

export function ruleRewritePass({
  order = 'bottom-up',
  enableConstFold = true,
  enablePredPush = true,
  enableProjPrune = true,
} = {}) {
  let ops = 7; // Scan -> Filter -> Project -> Join -> Filter -> Project -> Limit
  const applied = [];
  if (enableConstFold) {
    applied.push('ConstantFolding');
    ops -= 1;
  }
  if (enablePredPush) {
    applied.push('PushDownFilter');
    ops -= 1;
  }
  if (enableProjPrune) {
    applied.push('PruneColumns');
    ops -= 1;
  }
  const passes = applied.length === 0 ? 1 : order === 'bottom-up' ? 2 : 3;
  return {
    order,
    applied,
    remainingOps: ops,
    passes,
    note:
      applied.length === 0
        ? 'No rules enabled; raw logical plan executes unchanged (7 operators).'
        : `${order} traversal applies [${applied.join(' → ')}] in ${passes} fixpoint passes, shrinking plan to ${ops} operators.`,
  };
}

export function predicatePushdownJoin({
  joinType = 'LEFT',
  predicateSide = 'right',
  predicateLocation = 'WHERE',
} = {}) {
  if (joinType === 'INNER') {
    return {
      canPush: true,
      convertedJoin: 'INNER',
      reason: `For INNER JOIN, a ${predicateLocation} predicate on the ${predicateSide} side always pushes safely below the join.`,
    };
  }
  if (joinType === 'LEFT') {
    if (predicateSide === 'left' && predicateLocation === 'WHERE') {
      return {
        canPush: true,
        convertedJoin: 'LEFT',
        reason: 'Left-side WHERE predicate filters the preserved side before the join — always safe to push down.',
      };
    }
    if (predicateSide === 'right' && predicateLocation === 'ON') {
      return {
        canPush: true,
        convertedJoin: 'LEFT',
        reason: 'Right-side ON predicate filters candidate matches before NULL-padding — safe to push to the right input.',
      };
    }
    if (predicateSide === 'right' && predicateLocation === 'WHERE') {
      return {
        canPush: false,
        convertedJoin: 'INNER (if null-rejecting)',
        reason: 'Cannot push a right-side WHERE predicate directly under LEFT JOIN without first converting LEFT → INNER (if null-rejecting); otherwise unmatched left rows would wrongly reappear as NULL-padded!',
      };
    }
    return {
      canPush: false,
      convertedJoin: 'LEFT',
      reason: 'Left-side ON predicate cannot push to the left scan: rows failing ON must still appear with NULLs on the right!',
    };
  }
  // FULL
  return {
    canPush: false,
    convertedJoin: 'FULL',
    reason: `FULL OUTER JOIN preserves unmatched rows on both sides; pushing a ${predicateLocation} predicate on the ${predicateSide} side breaks NULL-preservation unless the join is simplified first.`,
  };
}

export function projectionPruningImpact({
  totalCols = 40,
  usedCols = 4,
  rowsM = 10,
  avgColBytes = 16,
} = {}) {
  const unprunedMB = Math.round((totalCols * rowsM * 1_000_000 * avgColBytes) / (1024 * 1024));
  const prunedMB = Math.round((usedCols * rowsM * 1_000_000 * avgColBytes) / (1024 * 1024));
  const savedPct = Math.round((1 - prunedMB / Math.max(1, unprunedMB)) * 100);
  return {
    totalCols,
    usedCols,
    unprunedMB,
    prunedMB,
    savedPct,
    note: `Pruning ${totalCols - usedCols} unused columns cuts scan + shuffle volume from ${unprunedMB} MB to ${prunedMB} MB (${savedPct}% reduction).`,
  };
}

export function expressionSimplifier({ exprCase = 'const-fold' } = {}) {
  const cases = {
    'const-fold': {
      input: 'price > (100 * 1.15) AND status = UPPER(\'open\')',
      output: 'price > 115.0 AND status = \'OPEN\'',
      rule: 'Constant folding',
      safe: true,
      note: 'Evaluates pure constant subexpressions once at plan time instead of per row.',
    },
    'bool-tautology': {
      input: '(region = \'APAC\' OR TRUE) AND active = TRUE',
      output: 'active = TRUE',
      rule: 'Boolean identity / tautology elimination',
      safe: true,
      note: 'Collapses `x OR TRUE → TRUE` and `TRUE AND y → y`, removing dead branches.',
    },
    'null-and-trap': {
      input: 'discount > 0 AND NULL',
      output: 'NULL (falsy in WHERE, NOT FALSE in NOT(...))',
      rule: 'Three-valued logic (Kleene)',
      safe: false,
      note: 'Cannot blindly rewrite `x AND NULL` to `FALSE` inside `NOT(...)` because `NOT(NULL)` is `NULL`, not `TRUE`!',
    },
    'contradiction': {
      input: 'qty > 10 AND qty < 5',
      output: 'FALSE → EmptyRelation',
      rule: 'Range contradiction elimination',
      safe: true,
      note: 'Proves the predicate is unsatisfiable and replaces the entire subtree with a zero-row EmptyRelation.',
    },
  };
  return cases[exprCase] || cases['const-fold'];
}

export function outerJoinSimplifier({
  joinType = 'LEFT',
  wherePred = 'r.amount > 100',
} = {}) {
  const preds = {
    'r.amount > 100': { nullRejectingRight: true, nullRejectingLeft: false },
    'r.id IS NULL': { nullRejectingRight: false, nullRejectingLeft: false },
    'COALESCE(r.amount, 0) > 100': { nullRejectingRight: true, nullRejectingLeft: false },
    'COALESCE(r.amount, 500) > 100': { nullRejectingRight: false, nullRejectingLeft: false },
    'l.region = \'US\'': { nullRejectingRight: false, nullRejectingLeft: true },
  };
  const p = preds[wherePred] || preds['r.amount > 100'];
  let resultJoin = joinType;
  if (joinType === 'LEFT' && p.nullRejectingRight) resultJoin = 'INNER';
  else if (joinType === 'RIGHT' && p.nullRejectingLeft) resultJoin = 'INNER';
  else if (joinType === 'FULL') {
    if (p.nullRejectingLeft && p.nullRejectingRight) resultJoin = 'INNER';
    else if (p.nullRejectingLeft) resultJoin = 'LEFT';
    else if (p.nullRejectingRight) resultJoin = 'RIGHT';
  }
  const simplified = resultJoin !== joinType;
  return {
    joinType,
    wherePred,
    resultJoin,
    simplified,
    note: simplified
      ? `Predicate \`${wherePred}\` rejects NULL-padded rows, safely simplifying ${joinType} OUTER JOIN → ${resultJoin} JOIN.`
      : `Predicate \`${wherePred}\` can still pass NULL-padded rows, so ${joinType} OUTER JOIN must be preserved.`,
  };
}

export function joinEliminationCheck({
  joinType = 'LEFT',
  rightUnique = true,
  rightColsReferenced = false,
  fkNotNull = true,
} = {}) {
  if (rightColsReferenced) {
    return {
      eliminated: false,
      reason: 'Cannot eliminate: output or filter references columns from the right table.',
    };
  }
  if (!rightUnique) {
    return {
      eliminated: false,
      reason: 'Cannot eliminate: join key is not unique on the right table, so the join could duplicate left rows.',
    };
  }
  if (joinType === 'LEFT') {
    return {
      eliminated: true,
      reason: 'Eliminated! LEFT JOIN to a unique key with no right columns used preserves every left row exactly once.',
    };
  }
  if (joinType === 'INNER' && fkNotNull) {
    return {
      eliminated: true,
      reason: 'Eliminated! Validated NOT NULL foreign key guarantees every left row matches exactly one unique right row.',
    };
  }
  return {
    eliminated: false,
    reason: 'Cannot eliminate INNER JOIN without a validated NOT NULL foreign-key constraint (unmatched or NULL keys would be filtered out).',
  };
}

export function subqueryUnnestingSim({
  subqKind = 'EXISTS',
  outerRowsK = 100,
  innerRowsK = 50,
} = {}) {
  const correlatedOpsM = Number((outerRowsK * innerRowsK).toFixed(1));
  const unnestedOpsM = Number(((outerRowsK + innerRowsK) / 1000).toFixed(2));
  const speedup = Math.round(correlatedOpsM / Math.max(0.01, unnestedOpsM));
  const rewriteMap = {
    EXISTS: 'LEFT SEMI JOIN (hash)',
    'NOT EXISTS': 'LEFT ANTI JOIN (hash)',
    'SCALAR-AGG': 'LEFT OUTER JOIN + GROUP BY correlation key (watch COUNT(*) = 0 vs NULL!)',
    IN: 'LEFT SEMI JOIN (watch NULL semantics for NOT IN!)',
  };
  return {
    subqKind,
    rewrite: rewriteMap[subqKind] || rewriteMap.EXISTS,
    correlatedOpsM,
    unnestedOpsM,
    speedup,
    note: `Rewrites correlated ${subqKind} into ${rewriteMap[subqKind]}, cutting work from ${correlatedOpsM}M probes to ${unnestedOpsM}M (~${speedup}× faster).`,
  };
}

export function cteStrategySim({
  refCount = 3,
  cteCostUnits = 100,
  pushdownGainPct = 70,
  strategy = 'auto',
} = {}) {
  const inlineCost = Math.round(refCount * cteCostUnits * (1 - pushdownGainPct / 100));
  const materializeCost = Math.round(cteCostUnits + refCount * 15);
  const chosen =
    strategy === 'inline' ? 'inline' :
    strategy === 'materialize' ? 'materialize' :
    inlineCost <= materializeCost ? 'inline' : 'materialize';
  const totalCost = chosen === 'inline' ? inlineCost : materializeCost;
  return {
    chosen,
    inlineCost,
    materializeCost,
    totalCost,
    note:
      chosen === 'inline'
        ? `Inlining wins (${inlineCost} vs ${materializeCost}): predicate pushdown per consumer shrinks each reference by ${pushdownGainPct}%.`
        : `Materializing once wins (${materializeCost} vs ${inlineCost}): avoids repeating ${refCount}× expensive CTE computation.`,
  };
}

export function transitiveFilterSim({
  tablesCount = 3,
  rowsPerTableM = 5,
  selectivityPct = 5,
  enabled = true,
} = {}) {
  const sel = selectivityPct / 100;
  const rowsScannedWithoutM = Number((rowsPerTableM * sel + (tablesCount - 1) * rowsPerTableM).toFixed(2));
  const rowsScannedWithM = Number((tablesCount * rowsPerTableM * sel).toFixed(2));
  const savedPct = Math.round((1 - rowsScannedWithM / Math.max(0.01, rowsScannedWithoutM)) * 100);
  return {
    enabled,
    scannedM: enabled ? rowsScannedWithM : rowsScannedWithoutM,
    inferredPredicates: enabled ? tablesCount - 1 : 0,
    savedPct: enabled ? savedPct : 0,
    note: enabled
      ? `Equivalence class propagates filter to ${tablesCount - 1} joined tables, cutting total scan rows from ${rowsScannedWithoutM}M to ${rowsScannedWithM}M (${savedPct}% saved).`
      : `Only the base table is filtered; ${tablesCount - 1} joined tables scan all ${(tablesCount - 1) * rowsPerTableM}M rows before the join.`,
  };
}
