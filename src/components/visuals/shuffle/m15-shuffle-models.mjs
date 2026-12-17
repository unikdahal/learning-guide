// Pure deterministic simulation models for Module 15 (Partitioning, exchange & shuffle, articles 1–8).

export function distributeQuerySim({
  dataGB = 500,
  nodes = 16,
  coordOverheadMs = 180,
} = {}) {
  const singleNodeSec = Number((dataGB / 2.0).toFixed(1)); // 2 GB/s single-node scan+compute
  const idealDistSec = dataGB / (2.0 * nodes);
  const netAndCoordSec = coordOverheadMs / 1000 + (dataGB * 0.08) / Math.max(1, nodes);
  const distSec = Number((idealDistSec + netAndCoordSec).toFixed(2));
  const speedup = Number((singleNodeSec / Math.max(0.01, distSec)).toFixed(1));
  return {
    singleNodeSec,
    distSec,
    speedup,
    note:
      dataGB <= 5
        ? `On tiny ${dataGB} GB data, coordination overhead (${coordOverheadMs} ms) eats much of the distributed gain — single-node DuckDB/DataFusion often wins!`
        : `Across ${nodes} nodes, ${dataGB} GB drops from ~${singleNodeSec}s to ~${distSec}s (~${speedup}× speedup despite shuffle/coordination cost).`,
  };
}

export function storageArchCompareSim({
  arch = 'disaggregated',
} = {}) {
  const map = {
    'shared-nothing': {
      elasticity: 'Poor (rebalancing terabytes on node add/remove)',
      locality: 'Highest (local NVMe directly attached to compute)',
      cloudFit: 'Legacy MPP (Teradata, Greenplum, classic HDFS)',
      note: 'Compute and storage scale in lockstep; replacing a failed node triggers massive data re-replication.',
    },
    'shared-disk': {
      elasticity: 'Moderate (compute scales over shared SAN/NAS)',
      locality: 'Medium (storage network / distributed lock manager)',
      cloudFit: 'Oracle RAC, Aurora / AlloyDB storage layer',
      note: 'Eliminates data movement on compute failover, but shared SAN bandwidth and page-lock coherence cap scale-out.',
    },
    'disaggregated': {
      elasticity: 'Instant (stateless compute scales independently of S3/GCS/ADLS)',
      locality: 'Local NVMe cache + high-bandwidth cloud object store',
      cloudFit: 'Modern cloud engines (Snowflake, Spark/Iceberg, Trino, BigQuery)',
      note: 'Separates cheap durable object storage from elastic spot/on-demand compute clusters.',
    },
  };
  return { arch, ...(map[arch] || map.disaggregated) };
}

export function partitioningSchemeSim({
  scheme = 'hash',
  partitions = 8,
} = {}) {
  const map = {
    hash: {
      guarantee: 'All identical join/group keys land in the exact same partition',
      skewRisk: 'High if one key is a heavy hitter',
      bestFor: 'Equi-joins (HashJoin / SortMergeJoin) and GROUP BY aggregations',
    },
    range: {
      guarantee: 'Global sort order across partitions (all keys in P_i ≤ P_{i+1})',
      skewRisk: 'Low if boundaries come from reservoir sampling',
      bestFor: 'Global ORDER BY, range joins, and sorted Parquet writes',
    },
    'round-robin': {
      guarantee: 'Perfectly balanced row counts across all partitions',
      skewRisk: 'Zero skew',
      bestFor: 'Parallel stateless filters, projections, and breaking input file skew',
    },
  };
  return { scheme, partitions, ...(map[scheme] || map.hash) };
}

export function stagesExchangeSim({
  hasJoin = true,
  hasGroupBy = true,
  hasGlobalOrder = false,
} = {}) {
  let exchanges = 0;
  const splits = ['Stage 0: Parallel TableScan + Filter'];
  if (hasJoin) {
    exchanges += 1;
    splits.push(`Exchange #${exchanges}: HashPartition(join_key) → Stage ${exchanges}: HashJoin`);
  }
  if (hasGroupBy) {
    exchanges += 1;
    splits.push(`Exchange #${exchanges}: HashPartition(group_key) → Stage ${exchanges}: FinalAggregate`);
  }
  if (hasGlobalOrder) {
    exchanges += 1;
    splits.push(`Exchange #${exchanges}: RangePartition(order_key) → Stage ${exchanges}: GlobalSort`);
  }
  return {
    stages: exchanges + 1,
    exchanges,
    pipeline: splits.join(' | '),
  };
}

export function shuffleCoreSim({
  mappers = 100,
  reducers = 200,
  shuffleGB = 40,
} = {}) {
  const networkFetches = mappers * reducers;
  const avgBlockKB = Math.round((shuffleGB * 1024 * 1024) / Math.max(1, networkFetches));
  return {
    mappers,
    reducers,
    networkFetches,
    avgBlockKB,
    note: `${mappers} mappers × ${reducers} reducers = ${networkFetches.toLocaleString()} logical shuffle blocks (~${avgBlockKB} KB avg block size).`,
  };
}

export function hashVsSortShuffleSim({
  mappers = 500,
  reducers = 1000,
  mode = 'sort',
} = {}) {
  if (mode === 'hash') {
    const files = mappers * reducers;
    return {
      mode: 'Classic Hash Shuffle',
      files,
      openBuffersPerMapper: reducers,
      note: `Creates M × R = ${files.toLocaleString()} tiny files on local disks and pins ${reducers} concurrent write buffers per mapper — explodes ext4/XFS inodes and page cache!`,
    };
  }
  const files = mappers * 2; // 1 .data + 1 .index per mapper
  return {
    mode: 'Sort-Based Shuffle (Spark default)',
    files,
    openBuffersPerMapper: 1,
    note: `Writes only 1 contiguous .data file + 1 tiny .index file per mapper (${files.toLocaleString()} total files vs ${(mappers * reducers).toLocaleString()} for hash shuffle).`,
  };
}

export function shuffleFileLayoutSim({
  mappers = 200,
  reducers = 200,
  blockSizeKB = 64,
} = {}) {
  const indexBytesPerMapper = (reducers + 1) * 8; // 8-byte u64 offset per reducer + end sentinel
  const totalReads = mappers * reducers;
  const smallReadRisk = blockSizeKB < 128 ? 'High (random small-I/O seeks on HDD/SSD)' : 'Low (healthy sequential fetch chunks)';
  return {
    indexBytesPerMapper,
    totalReads,
    smallReadRisk,
    note: `Each mapper writes a ${indexBytesPerMapper}-byte .index file of 8-byte offsets; reducers fetch ${totalReads.toLocaleString()} chunks at ~${blockSizeKB} KB (${smallReadRisk}).`,
  };
}

export function pushBasedShuffleSim({
  mappers = 500,
  reducers = 200,
  mergeFactor = 25,
  pushEnabled = true,
} = {}) {
  const pullFetches = mappers * reducers;
  const pushFetches = Math.ceil(mappers / mergeFactor) * reducers;
  const fetches = pushEnabled ? pushFetches : pullFetches;
  const reductionX = Number((pullFetches / Math.max(1, pushFetches)).toFixed(1));
  return {
    pushEnabled,
    fetches,
    reductionX: pushEnabled ? reductionX : 1,
    note: pushEnabled
      ? `Mappers asynchronously push blocks to designated merge servers, coalescing ${mergeFactor}× smaller blocks into sequential merged files — cutting reducer random fetches from ${pullFetches.toLocaleString()} to ${pushFetches.toLocaleString()} (${reductionX}× fewer)!`
      : `Standard pull shuffle forces each of ${reducers} reducers to issue ${mappers} small random reads (${pullFetches.toLocaleString()} total fetches).`,
  };
}
