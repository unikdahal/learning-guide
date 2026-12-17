// Pure deterministic simulation models for Module 16 extended (articles 11–12).

export function distTopKSim({
  partitions = 200,
  rowsPerPartK = 500,
  limitK = 50,
  localTopK = true,
} = {}) {
  const totalRows = partitions * rowsPerPartK * 1000;
  const shuffledRows = localTopK ? partitions * Math.min(limitK, rowsPerPartK * 1000) : totalRows;
  const reductionX = Number((totalRows / Math.max(1, shuffledRows)).toFixed(1));
  return {
    shuffledRows,
    reductionX,
    note: localTopK
      ? `Each of ${partitions} partitions keeps a ${limitK}-row bounded heap → shuffles only ${shuffledRows.toLocaleString()} rows (${reductionX}× reduction vs full sort).`
      : `Without local Top-K pushdown, all ${totalRows.toLocaleString()} rows must be range-shuffled and sorted before applying LIMIT ${limitK}.`,
  };
}

export function distWindowSim({
  hasPartitionBy = true,
  partitions = 64,
  dataGB = 80,
} = {}) {
  const activeTasks = hasPartitionBy ? partitions : 1;
  const maxTaskGB = Number((dataGB / activeTasks).toFixed(2));
  return {
    activeTasks,
    maxTaskGB,
    note: hasPartitionBy
      ? `PARTITION BY hash-distributes ${dataGB} GB across ${partitions} parallel window tasks (~${maxTaskGB} GB/task).`
      : `No PARTITION BY forces SinglePartition: all ${dataGB} GB funnels into 1 single task (severe bottleneck / OOM risk!).`,
  };
}
