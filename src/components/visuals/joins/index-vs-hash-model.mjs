// Pure cost-crossover model comparing Index Nested Loop Join vs Hash Join.
export function joinCostModel({ outerRows = 500, innerRows = 1_000_000, randomPenalty = 25 } = {}) {
  const outer = Math.max(1, Number(outerRows));
  const inner = Math.max(1000, Number(innerRows));
  const penalty = Math.max(2, Number(randomPenalty));
  const treeDepth = Math.max(2, Math.ceil(Math.log2(inner) / 7)); // ~128 fanout B-tree

  // Abstract I/O + probe cost units
  const indexCost = outer * (treeDepth * 0.4 + penalty);
  const hashCost = inner * 1.0 + outer * 1.2;
  const winner = indexCost <= hashCost ? 'index' : 'hash';
  const crossoverOuter = Math.round(inner / Math.max(1, treeDepth * 0.4 + penalty - 1.2));

  return {
    outerRows: outer,
    innerRows: inner,
    treeDepth,
    indexCost: Math.round(indexCost),
    hashCost: Math.round(hashCost),
    winner,
    crossoverOuter,
    outerSelectivityPct: Math.round((outer / inner) * 10000) / 100,
  };
}
