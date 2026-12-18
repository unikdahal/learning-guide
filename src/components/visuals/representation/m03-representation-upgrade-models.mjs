// Pure simulation models for Module 03 (Data Representation) rich SVG visual labs.

export function parquetRangeReadModel({
  rowGroups = 8,
  colsTotal = 20,
  colsProjected = 3,
  prunedRgPct = 75,
  rgMB = 128,
} = {}) {
  const totalMB = rowGroups * rgMB;
  const keptRGs = Math.max(1, Math.round(rowGroups * (1 - prunedRgPct / 100)));
  const projFrac = Math.min(1, colsProjected / Math.max(1, colsTotal));
  const scannedMB = Number((keptRGs * rgMB * projFrac + 0.5).toFixed(1)); // +0.5 MB footer
  const skippedPct = Number(((1 - scannedMB / Math.max(1, totalMB)) * 100).toFixed(1));
  return {
    rowGroups,
    keptRGs,
    colsTotal,
    colsProjected,
    totalMB,
    scannedMB,
    skippedPct: Math.max(0, skippedPct),
    gets: 1 + keptRGs, // 1 suffix GET for footer + 1 coalesced range GET per kept RG
  };
}

export function dremelLevelVisualModel({
  scenario = 'mixed-nested',
} = {}) {
  const cases = {
    'mixed-nested': {
      title: 'Record with 2 items, then empty list, then NULL list',
      schema: 'user { id: req, tags: optional list<optional string> } (maxR=1, maxD=3)',
      rows: [
        { val: '"rust"', r: 0, d: 3, meaning: 'New record (R=0), non-null leaf (D=3)' },
        { val: '"arrow"', r: 1, d: 3, meaning: 'Next element in same list (R=1), non-null leaf (D=3)' },
        { val: 'NULL', r: 0, d: 2, meaning: 'New record (R=0), list exists & has 1 NULL element (D=2)' },
        { val: '(empty)', r: 0, d: 1, meaning: 'New record (R=0), list is [] empty (D=1 < 2)' },
        { val: '(null list)', r: 0, d: 0, meaning: 'New record (R=0), tags list itself is NULL (D=0)' },
      ],
    },
    'deep-struct': {
      title: '2-level nested orders[].items[] (maxR=2, maxD=4)',
      schema: 'cust { orders: repeated { items: repeated string } } (maxR=2, maxD=4)',
      rows: [
        { val: '"cpu"', r: 0, d: 4, meaning: 'New customer, 1st order, 1st item' },
        { val: '"ram"', r: 2, d: 4, meaning: 'Same customer, same order, 2nd item (R=2)' },
        { val: '"ssd"', r: 1, d: 4, meaning: 'Same customer, NEW 2nd order (R=1), 1st item' },
        { val: '(no orders)', r: 0, d: 0, meaning: 'New customer with 0 orders (R=0, D=0)' },
      ],
    },
  };
  return cases[scenario] ?? cases['mixed-nested'];
}

export function arrowFlightWireModel({
  rowsM = 10,
  cols = 8,
  streams = 8,
  nicGbps = 10,
} = {}) {
  const rawMB = rowsM * cols * 8; // 8 bytes avg per cell
  const wireMBs = (nicGbps * 1000) / 8 * 0.82;
  // JDBC: single stream + heavy row-by-row text/binary serde (~180 MB/s per core)
  const jdbcSerdeSec = rawMB / 180;
  const jdbcWireSec = rawMB / Math.min(wireMBs, 400);
  const jdbcTotalSec = Number((jdbcSerdeSec + jdbcWireSec).toFixed(2));
  // Arrow Flight: zero row serde (~12 GB/s IPC framing) + parallel DoGet streams
  const flightSerdeSec = rawMB / (12000 * Math.min(streams, 4));
  const flightWireSec = rawMB / Math.min(wireMBs, 350 * streams);
  const flightTotalSec = Number((flightSerdeSec + flightWireSec).toFixed(2));
  return {
    rowsM,
    cols,
    streams,
    rawMB,
    jdbcSerdeSec: Number(jdbcSerdeSec.toFixed(2)),
    jdbcWireSec: Number(jdbcWireSec.toFixed(2)),
    jdbcTotalSec,
    flightSerdeSec: Number(flightSerdeSec.toFixed(3)),
    flightWireSec: Number(flightWireSec.toFixed(2)),
    flightTotalSec,
    speedup: Number((jdbcTotalSec / Math.max(0.01, flightTotalSec)).toFixed(1)),
  };
}

export function zeroCopyMemoryModel({
  boundary = 'c-data-ffi',
} = {}) {
  const cases = {
    'mmap-ipc': {
      copies: 0,
      cpuMBs: 12000,
      verdict: 'TRUE ZERO-COPY',
      hops: ['NVMe Page Cache (kernel)', 'Virtual addr map (mmap)', 'Arrow Buffer::from_custom_allocation'],
      caveat: 'Only true for uncompressed, 64-byte aligned Arrow IPC File format; page faults still happen on first touch.',
    },
    'c-data-ffi': {
      copies: 0,
      cpuMBs: 15000,
      verdict: 'TRUE ZERO-COPY (Pointer Handoff)',
      hops: ['Rust arrow-rs Buffer', 'FFI_ArrowArray struct (raw ptr)', 'PyArrow / DuckDB / C++ Velox consumer'],
      caveat: 'Zero bytes copied across languages; ownership transfers via the C Data Interface `release` callback.',
    },
    'parquet-decode': {
      copies: 2,
      cpuMBs: 1800,
      verdict: 'NOT ZERO-COPY (Decompress + Decode)',
      hops: ['Disk/S3 compressed page', 'Zstd/Snappy decompressed buffer (Copy 1)', 'Bit-unpacked / dict-decoded Arrow Array (Copy 2)'],
      caveat: 'Parquet is compressed and encoded on disk — it MUST be decoded into fresh Arrow buffers in RAM.',
    },
    'jvm-unsafe-row': {
      copies: 2,
      cpuMBs: 950,
      verdict: 'NOT ZERO-COPY (Columnar-to-Row Transpose)',
      hops: ['Arrow Columnar Buffers (off-heap)', 'JNI boundary + row transpose (Copy 1)', 'JVM UnsafeRow / Java Heap Objects (Copy 2)'],
      caveat: 'Crossing from native Arrow into JVM row operators destroys zero-copy and dominates hybrid Spark fallback time.',
    },
  };
  return cases[boundary] ?? cases['c-data-ffi'];
}
