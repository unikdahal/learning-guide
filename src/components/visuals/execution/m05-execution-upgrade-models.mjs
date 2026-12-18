// Pure simulation models for Module 05 (Execution Models) rich SVG visual labs.

export function execModelCycleBreakdown({
  selectivityPct = 30,
  numOps = 4,
} = {}) {
  const sel = Math.max(1, Math.min(100, Number(selectivityPct) || 30)) / 100;
  const ops = Math.max(2, Math.min(8, Number(numOps) || 4));
  // Estimated CPU cycles per input tuple across 4 execution engines (TPC-H Q1/Q6 style pipeline)
  const volcanoCall = Math.round(ops * 11.5 * (0.4 + 0.6 * sel));
  const volcanoWork = Math.round(ops * 4.5 * (0.3 + 0.7 * sel));
  const volcanoTotal = volcanoCall + volcanoWork;

  const matMem = Math.round(ops * 14 * (0.35 + 0.65 * sel));
  const matWork = Math.round(ops * 2.2 * (0.3 + 0.7 * sel));
  const matTotal = matMem + matWork;

  const vecCall = Math.max(1, Math.round(ops * 0.25));
  const vecWork = Math.round(ops * 1.45 * (0.35 + 0.65 * sel) + 1.5);
  const vecTotal = vecCall + vecWork;

  const compCall = 0;
  const compWork = Math.round(ops * 1.1 * (0.35 + 0.65 * sel) + 1.2);
  const compTotal = compCall + compWork;

  const maxCycles = Math.max(volcanoTotal, matTotal, vecTotal, compTotal, 1);
  const bars = [
    { id: 'volcano', label: 'Volcano (tuple-at-a-time)', overhead: volcanoCall, work: volcanoWork, total: volcanoTotal },
    { id: 'mat', label: 'Full Materialization (MonetDB)', overhead: matMem, work: matWork, total: matTotal },
    { id: 'vec', label: 'Vectorized (2048-row batch)', overhead: vecCall, work: vecWork, total: vecTotal },
    { id: 'comp', label: 'Compiled (HyPer LLVM)', overhead: compCall, work: compWork, total: compTotal },
  ].map((b) => ({
    ...b,
    overheadW: Math.round((b.overhead / maxCycles) * 330),
    workW: Math.round((b.work / maxCycles) * 330),
    totalW: Math.round((b.total / maxCycles) * 330),
  }));

  const speedup = (volcanoTotal / Math.max(1, vecTotal)).toFixed(1);
  return {
    selectivityPct: Math.round(sel * 100),
    numOps: ops,
    bars,
    speedup,
    note: `At ${Math.round(sel * 100)}% selectivity across ${ops} operators, Volcano spends ${volcanoCall}/${volcanoTotal} cycles on virtual next() dispatch & tuple copy, while Vectorized (${vecTotal} cyc/tup) and Compiled (${compTotal} cyc/tup) achieve ~${speedup}x lower per-tuple CPU cost.`,
  };
}

export function produceConsumeFlowModel({
  mode = 'compiled',
} = {}) {
  const isCompiled = mode === 'compiled';
  if (isCompiled) {
    return {
      mode,
      title: 'Data-Centric Compiled Pipeline (HyPer / Umbra produce-consume)',
      stages: [
        { x: 14, label: 'Scan(orders)', sub: 'for i in 0..n (register r1, r2)', hi: true },
        { x: 152, label: 'Filter(amt>100)', sub: 'inline cmp; jle next', hi: true },
        { x: 290, label: 'Project(amt*1.1)', sub: 'mulsd xmm0, xmm1 (in reg)', hi: true },
        { x: 428, label: 'HashAgg Sink', sub: 'probe HT (Pipeline Breaker)', hi: false },
      ],
      regResident: true,
      virtCallsPer1M: '1 (entire pipeline = 1 LLVM function)',
      l1TrafficBytesPerRow: 0,
      note: 'Compiled produce()/consume() keeps tuples in CPU registers across Scan -> Filter -> Project with zero virtual calls and zero intermediate buffer writes until the HashAgg pipeline breaker.',
    };
  }
  return {
    mode,
    title: 'Operator-Centric Volcano Pull Tree (next() boundary per operator)',
    stages: [
      { x: 14, label: 'Scan::next()', sub: 'write tuple -> slot', hi: false },
      { x: 152, label: 'Filter::next()', sub: 'vtable call + read slot', hi: false },
      { x: 290, label: 'Project::next()', sub: 'vtable call + copy row', hi: false },
      { x: 428, label: 'HashAgg::next()', sub: 'vtable call + probe HT', hi: false },
    ],
    regResident: false,
    virtCallsPer1M: '4,000,000 indirect vtable calls',
    l1TrafficBytesPerRow: 96,
    note: 'Volcano pull forces an indirect virtual call and tuple-slot transfer at every operator edge: 4M indirect jumps for 1M rows, wrecking I-cache and preventing cross-operator register allocation.',
  };
}

export function pipelinePushPullModel({
  direction = 'push',
} = {}) {
  const isPush = direction === 'push';
  return {
    direction,
    isPush,
    pipelines: [
      { id: 'P1', label: 'Pipeline 1 (Build)', ops: 'Scan(dim) -> Filter -> HashJoin[Build Sink]', breaker: 'Hash Table Materialized' },
      { id: 'P2', label: 'Pipeline 2 (Probe + Agg)', ops: 'Scan(fact) -> Probe(HT) -> HashAgg[Sink]', breaker: 'Agg Groups Materialized' },
      { id: 'P3', label: 'Pipeline 3 (Sort + Out)', ops: 'Scan(AggHT) -> TopN Sort -> Client Sink', breaker: 'Final Output' },
    ],
    arrowDir: isPush ? 'Source ──▶ Op ──▶ Sink (Data pushes forward)' : 'Root ◀── Op ◀── Source (Demand pulls upward)',
    note: isPush
      ? 'Push-based pipelines (DuckDB, HyPer, Velox) invert control: the leaf source drives a tight loop pushing vectors/tuples into operators until hitting a pipeline breaker (Build HT or HashAgg Sink). Naturally supports DAG fan-out and morsel scheduling.'
      : 'Pull-based pipelines (PostgreSQL, DataFusion Stream) pull batches from the root downward. Simple for LIMIT/early-termination, but DAG multi-consumer sharing requires explicit buffering/tee operators.',
  };
}

export function morselExchangeModel({
  skewFactor = 4,
  cores = 8,
} = {}) {
  const skew = Math.max(1, Math.min(8, Number(skewFactor) || 4));
  const c = Math.max(4, Math.min(16, Number(cores) || 8));
  // Exchange: static hash partition; hottest core gets skew/(c-1+skew) of total work
  const totalWork = 1000;
  const hotShare = skew / (c - 1 + skew);
  const coldShare = 1 / (c - 1 + skew);
  const exchangeWallMs = Math.round(totalWork * hotShare);
  const exchangeIdlePct = Math.round((1 - (totalWork / (exchangeWallMs * c))) * 100);

  // Morsel-driven: dynamic work-stealing of 100K-row morsels -> near-uniform wall time
  const morselWallMs = Math.round((totalWork / c) * 1.06);
  const morselIdlePct = Math.max(2, Math.round((1 - (totalWork / (morselWallMs * c))) * 100));

  // Async streams (Tokio): dynamic partition polling + cooperative yield overhead (~1.12x ideal)
  const asyncWallMs = Math.round((totalWork / c) * (1.1 + 0.08 * (skew - 1)));
  const maxMs = Math.max(exchangeWallMs, morselWallMs, asyncWallMs, 1);

  return {
    skewFactor: skew,
    cores: c,
    exchangeWallMs,
    exchangeIdlePct,
    morselWallMs,
    morselIdlePct,
    asyncWallMs,
    exchangeW: Math.round((exchangeWallMs / maxMs) * 320),
    morselW: Math.round((morselWallMs / maxMs) * 320),
    asyncW: Math.round((asyncWallMs / maxMs) * 320),
    speedup: (exchangeWallMs / Math.max(1, morselWallMs)).toFixed(2),
    note: `With ${skew}x partition skew across ${c} cores, static Exchange stalls at ${exchangeWallMs} ms (${exchangeIdlePct}% core time wasted waiting on the straggler), while morsel-driven work stealing finishes in ${morselWallMs} ms (${(exchangeWallMs / Math.max(1, morselWallMs)).toFixed(2)}x faster, only ${morselIdlePct}% idle).`,
  };
}

export function lateMatFusionModel({
  selectivityPct = 5,
  payloadCols = 12,
  fused = true,
} = {}) {
  const sel = Math.max(1, Math.min(100, Number(selectivityPct) || 5)) / 100;
  const cols = Math.max(2, Math.min(32, Number(payloadCols) || 12));
  const rowsM = 10; // 10M rows, 8 bytes per column
  // Early materialization: reads filter col + all payload cols for 100% of rows
  const earlyMB = Math.round(rowsM * (1 + cols) * 8);
  // Late materialization: reads filter col (100% rows) + payload cols only for matching rows (with 1.4x random-gather cache-line factor at moderate sel)
  const gatherFactor = sel < 0.15 ? 1.35 : 1.0;
  const lateMB = Math.round(rowsM * 8 + rowsM * sel * cols * 8 * gatherFactor);
  // Operator fusion saves intermediate vector round-trip writes (2 passes -> 1 pass in L1)
  const fusionSavedMB = fused ? Math.round(rowsM * sel * 24) : 0;
  const netLateMB = Math.max(80, lateMB - Math.round(fusionSavedMB * 0.4));
  const maxMB = Math.max(earlyMB, netLateMB, 1);

  const savedPct = Math.round((1 - netLateMB / earlyMB) * 100);
  const winner = netLateMB < earlyMB ? 'Late Materialization' : 'Early Materialization';

  return {
    selectivityPct: Math.round(sel * 100),
    payloadCols: cols,
    fused,
    earlyMB,
    lateMB: netLateMB,
    fusionSavedMB,
    savedPct,
    winner,
    earlyW: Math.round((earlyMB / maxMB) * 320),
    lateW: Math.round((netLateMB / maxMB) * 320),
    note: `For 10M rows with ${cols} payload columns at ${Math.round(sel * 100)}% selectivity, Early Materialization touches ${earlyMB} MB vs ${netLateMB} MB for Late Materialization${fused ? ' + fused projection' : ''} (${savedPct >= 0 ? `-${savedPct}%` : `+${Math.abs(savedPct)}%`} DRAM traffic -> ${winner} wins).`,
  };
}
