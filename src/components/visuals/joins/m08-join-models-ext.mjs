// Pure simulation models for Module 08 (remaining 12 articles: #07, #09–#17, #19–#20)

export function hashFunctionBench({ algo = 'wyhash', keyBytes = 16, rows = 1_000_000 }) {
  const specs = {
    siphash: { cpb: 3.4, avalanche: 0.999, collisionRisk: 'Negligible (crypto)', throughputGBs: 2.1 },
    xxh3: { cpb: 0.28, avalanche: 0.998, collisionRisk: 'Negligible', throughputGBs: 24.0 },
    wyhash: { cpb: 0.24, avalanche: 0.998, collisionRisk: 'Negligible', throughputGBs: 26.5 },
    fnv1a: { cpb: 1.8, avalanche: 0.62, collisionRisk: 'High on sequential integers', throughputGBs: 3.6 },
    crc32c: { cpb: 0.18, avalanche: 0.85, collisionRisk: 'Moderate (32-bit; needs mixing)', throughputGBs: 31.0 },
  };
  const s = specs[algo] || specs.wyhash;
  const totalBytes = rows * keyBytes;
  const timeMs = +((totalBytes / (s.throughputGBs * 1e9)) * 1000).toFixed(2);
  const cyclesPerKey = +(s.cpb * keyBytes + 4).toFixed(1);
  return { algo, keyBytes, rows, timeMs, cyclesPerKey, avalanche: s.avalanche, collisionRisk: s.collisionRisk };
}

export function vectorizedProbePipeline({ batchSize = 2048, matchRate = 0.15, prefetchDist = 8 }) {
  const matched = Math.round(batchSize * matchRate);
  // Tuple-at-a-time suffers ~1 DRAM stall (65 ns) per row; vectorized with prefetch hides latency via MLP
  const tupleNsPerRow = 68;
  const mlpFactor = Math.min(8, Math.max(1, prefetchDist === 0 ? 1.4 : prefetchDist * 0.75));
  const vecHashNs = 2.2;
  const vecLookupNs = 65 / mlpFactor;
  const vecGatherNs = matchRate * 14;
  const vecNsPerRow = +(vecHashNs + vecLookupNs + vecGatherNs).toFixed(1);
  const speedup = +(tupleNsPerRow / vecNsPerRow).toFixed(2);
  return { batchSize, matched, tupleNsPerRow, vecNsPerRow, speedup, prefetchDist };
}

export function hashOuterSemiAnti({ joinType = 'LEFT_OUTER' }) {
  // Build side (R): (1, r1), (1, r2), (2, r3), (4, r4)
  // Probe side (L): (1, l1), (2, l2), (3, l3)
  const build = [
    { k: 1, r: 'r1' },
    { k: 1, r: 'r2' },
    { k: 2, r: 'r3' },
    { k: 4, r: 'r4' },
  ];
  const probe = [
    { k: 1, l: 'l1' },
    { k: 2, l: 'l2' },
    { k: 3, l: 'l3' },
  ];
  const matchedBuild = new Set();
  const rows = [];
  let earlyStops = 0;

  for (const p of probe) {
    const matches = build.map((b, idx) => ({ b, idx })).filter(({ b }) => b.k === p.k);
    if (joinType === 'LEFT_SEMI') {
      if (matches.length > 0) {
        rows.push(`${p.l} (k=${p.k})`);
        if (matches.length > 1) earlyStops += 1;
      }
    } else if (joinType === 'LEFT_ANTI') {
      if (matches.length === 0) rows.push(`${p.l} (k=${p.k})`);
    } else if (joinType === 'LEFT_OUTER') {
      if (matches.length === 0) rows.push(`(${p.l}, NULL)`);
      else matches.forEach(({ b, idx }) => { matchedBuild.add(idx); rows.push(`(${p.l}, ${b.r})`); });
    } else if (joinType === 'RIGHT_OUTER' || joinType === 'FULL_OUTER') {
      if (matches.length === 0 && joinType === 'FULL_OUTER') rows.push(`(${p.l}, NULL)`);
      matches.forEach(({ b, idx }) => { matchedBuild.add(idx); rows.push(`(${p.l}, ${b.r})`); });
    }
  }
  if (joinType === 'RIGHT_OUTER' || joinType === 'FULL_OUTER') {
    build.forEach((b, idx) => {
      if (!matchedBuild.has(idx)) rows.push(`(NULL, ${b.r})`);
    });
  }
  const needsMatchBitset = joinType === 'RIGHT_OUTER' || joinType === 'FULL_OUTER';
  return { joinType, rows, count: rows.length, earlyStops, needsMatchBitset };
}

export function nullAwareAntiJoin({ probeKeys = [1, 2, null, 3], buildKeys = [2, null], mode = 'NOT_IN' }) {
  const buildEmpty = buildKeys.length === 0;
  const buildHasNull = buildKeys.some((k) => k === null);
  const buildSet = new Set(buildKeys.filter((k) => k !== null));

  if (mode === 'NOT_IN') {
    if (buildEmpty) return { mode, output: [...probeKeys], shortCircuited: false, reason: 'Build side empty → all probe rows survive.' };
    if (buildHasNull) return { mode, output: [], shortCircuited: true, reason: 'Build side contains NULL → x != NULL is UNKNOWN for every row → 0 rows.' };
    const output = probeKeys.filter((k) => k !== null && !buildSet.has(k));
    return { mode, output, shortCircuited: false, reason: 'NULL probe keys suppressed; non-null unmatched keys emitted.' };
  }
  // Standard NOT EXISTS (non-null-aware)
  const output = probeKeys.filter((k) => k === null || !buildSet.has(k));
  return { mode, output, shortCircuited: false, reason: 'NOT EXISTS ignores NULLs on both sides; unmatched rows (including NULL) survive.' };
}

export function skewAndDuplicateJoin({ buildRows = 100_000, hotKeyShare = 0.25, probeRows = 1_000_000, batchCap = 2048 }) {
  const hotBuildCount = Math.max(1, Math.round(buildRows * hotKeyShare));
  const hotProbeCount = Math.max(1, Math.round(probeRows * hotKeyShare));
  const hotOutputRows = hotBuildCount * hotProbeCount;
  const coldOutputRows = Math.round(probeRows * (1 - hotKeyShare));
  const totalOutputRows = hotOutputRows + coldOutputRows;
  const amplification = +(totalOutputRows / probeRows).toFixed(1);
  const outputBatches = Math.ceil(totalOutputRows / batchCap);
  const needsResumeState = hotBuildCount > batchCap;
  return { hotBuildCount, hotProbeCount, hotOutputRows, totalOutputRows, amplification, outputBatches, needsResumeState };
}

export function graceHashJoinPlan({ buildMB = 4096, probeMB = 16384, memBudgetMB = 512, fudge = 1.25 }) {
  const requiredPartitions = Math.max(2, Math.ceil((buildMB * fudge) / memBudgetMB));
  const partitions = 1 << Math.ceil(Math.log2(requiredPartitions));
  const perPartBuildMB = +(buildMB / partitions).toFixed(1);
  const totalDiskWriteMB = buildMB + probeMB;
  const totalDiskReadMB = buildMB + probeMB;
  const ioAmplification = 2.0; // Grace writes and reads 100% of both sides
  return { partitions, perPartBuildMB, totalDiskWriteMB, totalDiskReadMB, ioAmplification, fitsPerPart: perPartBuildMB * fudge <= memBudgetMB };
}

export function hybridHashJoinPlan({ buildMB = 1024, probeMB = 4096, memBudgetMB = 512, fudge = 1.25 }) {
  const totalBuildFootprint = buildMB * fudge;
  if (totalBuildFootprint <= memBudgetMB) {
    return { residentFraction: 1, spilledMB: 0, savedDiskMB: (buildMB + probeMB) * 2, partitions: 1 };
  }
  // Reserve 16 MB for output buffers across spilled partitions; rest holds resident partition 0
  const bufferReserveMB = 32;
  const residentCapMB = Math.max(0, memBudgetMB - bufferReserveMB);
  const residentFraction = +Math.min(0.95, residentCapMB / totalBuildFootprint).toFixed(2);
  const spilledBuildMB = Math.round(buildMB * (1 - residentFraction));
  const spilledProbeMB = Math.round(probeMB * (1 - residentFraction));
  const spilledMB = spilledBuildMB + spilledProbeMB;
  const graceTotalIO = (buildMB + probeMB) * 2;
  const hybridTotalIO = spilledMB * 2;
  const savedDiskMB = graceTotalIO - hybridTotalIO;
  const partitions = Math.max(2, Math.ceil((spilledBuildMB * fudge) / Math.max(64, memBudgetMB - 64)) + 1);
  return { residentFraction, spilledMB, savedDiskMB, partitions };
}

export function radixPartitionPlan({ rows = 16_000_000, radixBits = 10, l2CacheKB = 512, tlbEntries = 64 }) {
  const fanout = 1 << radixBits;
  const bytesPerRow = 16;
  const partitionBytesKB = +((rows * bytesPerRow) / fanout / 1024).toFixed(1);
  const fitsL2 = partitionBytesKB <= l2CacheKB * 0.7;
  const tlbThrash = fanout > tlbEntries;
  const passes = tlbThrash ? 2 : 1;
  const perPassFanout = passes === 2 ? (1 << Math.ceil(radixBits / 2)) : fanout;
  return { fanout, partitionBytesKB, fitsL2, tlbThrash, passes, perPassFanout };
}

export function spillHashJoinSim({ buildMB = 2048, memBudgetMB = 512, partitions = 16, skewFactor = 1.0 }) {
  const avgPartMB = buildMB / partitions;
  const hottestPartMB = +(avgPartMB * skewFactor).toFixed(1);
  const partitionsToSpill = Math.min(partitions, Math.max(0, Math.ceil((buildMB * 1.25 - memBudgetMB) / (avgPartMB * 1.25))));
  const needsRecursiveSpill = hottestPartMB * 1.25 > memBudgetMB;
  const spilledBuildMB = Math.round(partitionsToSpill * avgPartMB);
  return { avgPartMB: +avgPartMB.toFixed(1), hottestPartMB, partitionsToSpill, spilledBuildMB, needsRecursiveSpill };
}

export function joinOrderCost({ aRows = 1_000_000, bRows = 100_000, cRows = 1_000, selAB = 0.05, selBC = 0.01 }) {
  // Left-deep (A ⋈ B) ⋈ C vs (C ⋈ B) ⋈ A
  const abInter = Math.round(aRows * bRows * selAB / 100_000);
  const costABFirst = abInter + Math.round(abInter * cRows * selBC / 1_000);
  const cbInter = Math.round(cRows * bRows * selBC / 1_000);
  const costCBFirst = cbInter + Math.round(cbInter * aRows * selAB / 100_000);
  const ratio = +(Math.max(costABFirst, costCBFirst) / Math.max(1, Math.min(costABFirst, costCBFirst))).toFixed(1);
  const winner = costCBFirst <= costABFirst ? '(C ⋈ B) ⋈ A' : '(A ⋈ B) ⋈ C';
  return { abInter, cbInter, costABFirst, costCBFirst, ratio, winner };
}

export function asOfJoinMatch({ direction = 'backward', tolerance = 5 }) {
  const trades = [
    { id: 'T1', ts: 10 },
    { id: 'T2', ts: 15 },
    { id: 'T3', ts: 22 },
  ];
  const quotes = [
    { id: 'Q1', ts: 8, px: 100 },
    { id: 'Q2', ts: 12, px: 102 },
    { id: 'Q3', ts: 21, px: 105 },
  ];
  const matches = trades.map((t) => {
    let best = null;
    for (const q of quotes) {
      const diff = direction === 'backward' ? t.ts - q.ts : q.ts - t.ts;
      if (diff >= 0 && diff <= tolerance) {
        if (!best || diff < best.diff) best = { q, diff };
      }
    }
    return { trade: t.id, ts: t.ts, quote: best ? `${best.q.id}@${best.q.ts} ($${best.q.px})` : 'NULL' };
  });
  return { direction, tolerance, matches };
}

export function wcojTriangleCompare({ n = 1000 }) {
  // Graph with N edges in a star+clique hybrid: binary join intermediate = O(N^2), AGM bound = N^1.5
  const binaryIntermediate = n * n;
  const agmBound = Math.round(Math.pow(n, 1.5));
  const speedup = +(binaryIntermediate / Math.max(1, agmBound)).toFixed(1);
  return { n, binaryIntermediate, agmBound, speedup };
}
