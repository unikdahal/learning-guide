// Pure simulation models for Module 02 (Hardware) upgraded visual SVG labs.

export function rustSimdDispatchModel({
  route = 'runtime-dispatch',
  isa = 'avx2',
  dtype = 'i32',
} = {}) {
  const bytesPerElem = { i8: 1, i32: 4, i64: 8, f64: 8 }[dtype] ?? 4;
  const isaBits = { scalar: 64, neon: 128, sse42: 128, avx2: 256, avx512: 512 };
  const routeMeta = {
    'auto-vec': {
      safety: '100% safe Rust',
      portability: 'All targets (depends on -C target-cpu)',
      codegenRisk: 'Medium (bounds checks or float order can silently block LLVM)',
      efficiency: 0.86,
      asm: 'vpaddd ymm0, ymm0, ymmword ptr [rdi + 4*rcx]',
    },
    'target-feature': {
      safety: '100% safe (with #[target_feature] unsafe call)',
      portability: 'Crashes with SIGILL if binary runs on older CPU without check',
      codegenRisk: 'Low (explicit ISA enabled for LLVM vectorizer)',
      efficiency: 0.94,
      asm: 'vpaddd zmm0, zmm0, zmmword ptr [rdi + 4*rcx]',
    },
    'runtime-dispatch': {
      safety: 'Unsafe only at dispatch boundary (is_x86_feature_detected!)',
      portability: 'Single portable binary; picks widest ISA at startup',
      codegenRisk: 'Low (DataFusion / arrow-rs / ClickHouse production pattern)',
      efficiency: 0.96,
      asm: 'call is_x86_feature_detected!("avx2") -> dispatch_avx2_sum()',
    },
    'intrinsics': {
      safety: 'Unsafe per intrinsic call (core::arch)',
      portability: 'Per-architecture code paths (x86_64 + aarch64 + scalar)',
      codegenRisk: 'Zero (exact instruction control for gather/permute/compress)',
      efficiency: 1.0,
      asm: '_mm256_add_epi32(acc, _mm256_loadu_si256(ptr))',
    },
  };
  const meta = routeMeta[route] ?? routeMeta['runtime-dispatch'];
  const lanes = Object.fromEntries(
    Object.entries(isaBits).map(([k, bits]) => [k, Math.max(1, Math.floor((bits / 8) / bytesPerElem))])
  );
  const activeLanes = lanes[isa] ?? lanes.avx2;
  const estSpeedup = Number((activeLanes * meta.efficiency).toFixed(2));
  return {
    route,
    isa,
    dtype,
    lanes,
    activeLanes,
    estSpeedup,
    ...meta,
  };
}

export function tlbReachModel({
  workingSetMB = 512,
  pageSize = '4k',
  l1Entries = 64,
  l2Entries = 1536,
} = {}) {
  const pageKB = { '4k': 4, '2m': 2048, '1g': 1048576 }[pageSize] ?? 4;
  const l1ReachMB = (l1Entries * pageKB) / 1024;
  const l2ReachMB = (l2Entries * pageKB) / 1024;
  const coveragePct = Math.min(100, Number(((l2ReachMB / Math.max(1, workingSetMB)) * 100).toFixed(2)));
  const missRate = Math.max(0, 1 - coveragePct / 100);
  // 4-level x86-64 radix walk (~30-60 ns penalty on cold page table entries)
  const walkPenaltyNs = Number((missRate * (pageSize === '4k' ? 42 : pageSize === '2m' ? 28 : 14)).toFixed(1));
  const pagesNeeded = Math.ceil((workingSetMB * 1024) / pageKB);
  return {
    workingSetMB,
    pageSize,
    l1ReachMB: Number(l1ReachMB.toFixed(2)),
    l2ReachMB: Number(l2ReachMB.toFixed(1)),
    coveragePct,
    walkPenaltyNs,
    pagesNeeded,
    note:
      coveragePct >= 99.9
        ? `Working set (${workingSetMB} MB) fits completely inside L2 dTLB reach (${l2ReachMB.toFixed(1)} MB) — zero page-walk stalls.`
        : `L2 dTLB covers only ${coveragePct}% of ${workingSetMB} MB (${pagesNeeded.toLocaleString()} pages) — random probes pay ~${walkPenaltyNs} ns extra page-walk penalty.`,
  };
}

export function mlpLittlesLawModel({
  chains = 8,
  dramLatencyNs = 80,
  lfbSlots = 12,
  lineBytes = 64,
  channelCeilingGBs = 45,
} = {}) {
  const effectiveInFlight = Math.min(chains, lfbSlots);
  const rawGBs = (effectiveInFlight * lineBytes) / dramLatencyNs; // bytes/ns == GB/s
  const achievedGBs = Number(Math.min(rawGBs, channelCeilingGBs).toFixed(2));
  const bottleneck =
    chains < lfbSlots && rawGBs < channelCeilingGBs
      ? 'Dependency-chain bound (too few independent misses)'
      : rawGBs >= channelCeilingGBs
      ? 'DRAM memory-channel bandwidth ceiling'
      : 'CPU Line Fill Buffer (LFB) slot ceiling';
  return {
    chains,
    dramLatencyNs,
    lfbSlots,
    effectiveInFlight,
    achievedGBs,
    channelCeilingGBs,
    utilizationPct: Number(((achievedGBs / channelCeilingGBs) * 100).toFixed(1)),
    bottleneck,
  };
}

export function nvmeQueueDepthModel({
  queueDepth = 16,
  blockKB = 128,
  mode = 'direct-uring',
  maxGBs = 6.4,
  baseLatencyUs = 75,
} = {}) {
  const modeFactor = mode === 'direct-uring' ? 1.0 : mode === 'buffered-pread' ? 0.72 : 0.55;
  // Little's Law saturation curve for NVMe parallelism
  const effConcurrency = Math.min(queueDepth, 32);
  const latencyUs = Number((baseLatencyUs * (1 + Math.max(0, queueDepth - 16) * 0.045)).toFixed(0));
  const iops = Math.round((effConcurrency / (latencyUs / 1e6)) * modeFactor);
  const rawGBs = (iops * blockKB) / (1024 * 1024);
  const throughputGBs = Number(Math.min(maxGBs * modeFactor, rawGBs).toFixed(2));
  return {
    queueDepth,
    blockKB,
    mode,
    latencyUs,
    iops,
    throughputGBs,
    maxGBs,
    saturationPct: Number(((throughputGBs / maxGBs) * 100).toFixed(1)),
  };
}

export function shuffleNetworkModel({
  shuffleGB = 40,
  nodes = 16,
  msgKB = 64,
  nicGbps = 25,
  nagleTrap = false,
} = {}) {
  const remoteFrac = (nodes - 1) / Math.max(1, nodes);
  const remoteGB = shuffleGB * remoteFrac;
  const clusterWireGBs = (nodes * (nicGbps / 8)) * 0.82; // ~82% TCP payload efficiency
  const wireSec = remoteGB / Math.max(0.1, clusterWireGBs);
  const numMsgs = Math.ceil((remoteGB * 1024 * 1024) / Math.max(1, msgKB));
  const rttOverheadSec = (numMsgs * 0.000045) / (nodes * 4); // 45 us per RPC amortized across parallel connections
  const naglePenaltySec = nagleTrap ? Math.min(18, (numMsgs / (nodes * 64)) * 0.04) : 0;
  const totalSec = Number((wireSec + rttOverheadSec + naglePenaltySec).toFixed(2));
  return {
    shuffleGB,
    nodes,
    msgKB,
    nicGbps,
    remoteGB: Number(remoteGB.toFixed(1)),
    wireSec: Number(wireSec.toFixed(2)),
    rttOverheadSec: Number(rttOverheadSec.toFixed(2)),
    naglePenaltySec: Number(naglePenaltySec.toFixed(2)),
    totalSec,
  };
}

export function perfCountersModel({
  workload = 'hash-probe',
} = {}) {
  const profiles = {
    'columnar-scan': {
      name: 'Vectorized Columnar Scan (SIMD)',
      ipc: 3.1,
      l3Mpki: 2.1,
      branchMpki: 0.4,
      dtlbMpki: 0.2,
      diagnosis: 'Healthy Retiring / DRAM Bandwidth Bound — hardware prefetcher hides L3 latency cleanly.',
      fix: 'Compress columns further (dictionary/bit-packing) or push predicates to skip row groups.',
    },
    'branchy-filter': {
      name: 'Branchy Filter @ 50% Selectivity',
      ipc: 0.72,
      l3Mpki: 1.8,
      branchMpki: 34.5,
      dtlbMpki: 0.3,
      diagnosis: 'Severe Bad Speculation — 34.5 branch mispredictions per 1,000 instructions flush the pipeline.',
      fix: 'Convert `if (col[i] > k)` into branchless selection vector / SIMD bitmask evaluation.',
    },
    'hash-probe': {
      name: 'Large Hash Join Probe (256 MB table, 4 KB pages)',
      ipc: 0.48,
      l3Mpki: 41.2,
      branchMpki: 3.1,
      dtlbMpki: 18.6,
      diagnosis: 'Memory & dTLB Bound — random probes miss L3 (41 MPKI) and trigger 4-level page walks (18.6 dTLB MPKI).',
      fix: 'Enable 2 MB Transparent Huge Pages, add software prefetching (`_mm_prefetch`), or radix-partition build table.',
    },
    'false-sharing': {
      name: 'Multi-threaded Shared Counter (unpadded)',
      ipc: 0.35,
      l3Mpki: 28.4,
      branchMpki: 0.8,
      dtlbMpki: 0.2,
      diagnosis: 'Cache-Coherence Bouncing (HITM) — cores fight over the same 64-byte cache line on every increment.',
      fix: 'Switch to thread-local accumulators or pad per-thread slots with `#[repr(align(64))]`.',
    },
  };
  return profiles[workload] ?? profiles['hash-probe'];
}
