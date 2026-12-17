import test from 'node:test';
import assert from 'node:assert/strict';
import {
  rustSimdDispatchModel,
  tlbReachModel,
  mlpLittlesLawModel,
  nvmeQueueDepthModel,
  shuffleNetworkModel,
  perfCountersModel,
} from '../../src/components/visuals/hardware/m02-hardware-upgrade-models.mjs';

test('M02 upgrade models compute physically consistent hardware curves', () => {
  const simd = rustSimdDispatchModel({ route: 'runtime-dispatch', isa: 'avx2', dtype: 'i32' });
  assert.equal(simd.activeLanes, 8);
  assert.ok(simd.estSpeedup > 6);

  const tlb4k = tlbReachModel({ workingSetMB: 512, pageSize: '4k' });
  const tlb2m = tlbReachModel({ workingSetMB: 512, pageSize: '2m' });
  assert.ok(tlb2m.coveragePct > tlb4k.coveragePct);
  assert.equal(tlb2m.walkPenaltyNs, 0);

  const mlp1 = mlpLittlesLawModel({ chains: 1, dramLatencyNs: 80 });
  const mlp8 = mlpLittlesLawModel({ chains: 8, dramLatencyNs: 80 });
  assert.ok(mlp8.achievedGBs > mlp1.achievedGBs * 5);

  const qd1 = nvmeQueueDepthModel({ queueDepth: 1, blockKB: 128 });
  const qd32 = nvmeQueueDepthModel({ queueDepth: 32, blockKB: 128 });
  assert.ok(qd32.throughputGBs > qd1.throughputGBs * 2);

  const netClean = shuffleNetworkModel({ shuffleGB: 40, nodes: 16, msgKB: 64, nagleTrap: false });
  const netNagle = shuffleNetworkModel({ shuffleGB: 40, nodes: 16, msgKB: 64, nagleTrap: true });
  assert.ok(netNagle.totalSec > netClean.totalSec);

  const branchy = perfCountersModel({ workload: 'branchy-filter' });
  assert.ok(branchy.branchMpki > 20);
  const probe = perfCountersModel({ workload: 'hash-probe' });
  assert.ok(probe.l3Mpki > 30 && probe.dtlbMpki > 10);
});
