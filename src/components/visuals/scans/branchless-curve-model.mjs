// Pure analytical cost model for branching vs branchless filter evaluation across selectivity [0, 1].
export function cyclesPerRow({ selectivity = 0.5, mispredictPenalty = 16, branchBase = 2.0, branchlessCost = 4.2 } = {}) {
  const s = Math.max(0, Math.min(1, Number(selectivity)));
  const penalty = Math.max(4, Math.min(30, Number(mispredictPenalty)));
  // Idealized local predictor misprediction probability peaks at 0.5: 2 * s * (1 - s) * 0.5 = s * (1 - s)
  // For random Bernoulli(s) with optimal static bias, mispredict rate = min(s, 1 - s).
  const mispredictRate = Math.min(s, 1 - s);
  const branching = branchBase + mispredictRate * penalty;
  const branchless = branchlessCost;
  const winner = branching < branchless ? 'branching' : branching > branchless ? 'branchless' : 'tie';
  // Crossover selectivity where branchBase + s * penalty = branchlessCost
  const crossover = Math.max(0, Math.min(0.5, (branchlessCost - branchBase) / penalty));
  return {
    selectivity: s,
    mispredictRate,
    branching: Math.round(branching * 100) / 100,
    branchless: Math.round(branchless * 100) / 100,
    winner,
    crossoverLowPct: Math.round(crossover * 1000) / 10,
    crossoverHighPct: Math.round((1 - crossover) * 1000) / 10,
  };
}

export function sampleCurve(mispredictPenalty = 16) {
  const pts = [];
  for (let pct = 0; pct <= 100; pct += 5) {
    pts.push(cyclesPerRow({ selectivity: pct / 100, mispredictPenalty }));
  }
  return pts;
}
