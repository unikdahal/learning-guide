// Pure deterministic simulation models for Module 12 (Logical optimization, articles 6–10).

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
