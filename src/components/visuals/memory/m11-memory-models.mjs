// Pure simulation models for Module 11 Memory & Spilling (#01–#02)

export function memoryManagementCompare({ queries = 8, peakPerQueryMB = 1536, nodeRamGB = 8 }) {
  const totalDemandMB = queries * peakPerQueryMB;
  const nodeRamMB = nodeRamGB * 1024;
  const unmanagedOom = totalDemandMB > nodeRamMB;
  const managedQuotaMB = Math.floor((nodeRamMB * 0.75) / queries);
  return { queries, peakPerQueryMB, totalDemandMB, nodeRamMB, unmanagedOom, managedQuotaMB };
}

export function memoryPoolReservation({ poolCapMB = 512, opAMb = 300, opBMb = 260, policy = 'fair' }) {
  const totalReq = opAMb + opBMb;
  if (totalReq <= poolCapMB) {
    return { grantedA: opAMb, grantedB: opBMb, spilled: false, policy, note: 'Both operators fit inside pool without spilling.' };
  }
  if (policy === 'greedy') {
    return { grantedA: opAMb, grantedB: poolCapMB - opAMb, spilled: true, policy, note: 'Greedy pool gives A 300 MB; B hits cap early and spills.' };
  }
  const fairShare = Math.floor(poolCapMB / 2);
  return { grantedA: Math.min(opAMb, fairShare), grantedB: Math.min(opBMb, fairShare), spilled: true, policy, note: `FairSpillPool caps each spillable consumer at ${fairShare} MB so both make progress.` };
}
