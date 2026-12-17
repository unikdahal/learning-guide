// Pure analytical transfer-time model comparing Row JDBC vs Arrow IPC Stream vs Parallel Arrow Flight.
export function transferModel({ datasetMB = 500, endpoints = 4, linkGbps = 10 } = {}) {
  const mb = Math.max(10, Number(datasetMB));
  const workers = Math.max(1, Math.min(16, Number(endpoints)));
  const gbps = Math.max(1, Number(linkGbps));
  const netMBps = (gbps * 1000) / 8; // decimal MB/s

  // Row-oriented JDBC: heavy per-row serialize + single stream + heavy per-row deserialize
  const jdbcSerMs = mb * 4.5;
  const jdbcNetMs = (mb / netMBps) * 1000;
  const jdbcDeserMs = mb * 4.5;
  const jdbcTotalMs = Math.round(jdbcSerMs + jdbcNetMs + jdbcDeserMs);

  // Single-stream Arrow IPC: minimal framing overhead, no row-to-columnar conversion
  const ipcSerMs = mb * 0.25;
  const ipcNetMs = (mb / netMBps) * 1000;
  const ipcDeserMs = mb * 0.15;
  const ipcTotalMs = Math.round(ipcSerMs + ipcNetMs + ipcDeserMs);

  // Parallel Arrow Flight: N concurrent DoGet streams scaling up to aggregate NIC capacity
  const effectiveParallel = Math.min(workers, 8);
  const flightSerMs = (mb * 0.25) / effectiveParallel;
  const flightNetMs = (mb / (netMBps * Math.min(workers, 4))) * 1000;
  const flightDeserMs = (mb * 0.15) / effectiveParallel;
  const flightTotalMs = Math.round(12 + flightSerMs + flightNetMs + flightDeserMs); // +12ms GetFlightInfo RTT

  return {
    datasetMB: mb,
    endpoints: workers,
    jdbcTotalMs,
    ipcTotalMs,
    flightTotalMs,
    speedupVsJdbc: Math.round((jdbcTotalMs / Math.max(1, flightTotalMs)) * 10) / 10,
  };
}
