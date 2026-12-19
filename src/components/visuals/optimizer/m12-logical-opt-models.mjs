// Pure deterministic simulation models for Module 12 (Logical optimization, article 10).

export function transitiveFilterSim({
  tablesCount = 3,
  rowsPerTableM = 5,
  selectivityPct = 5,
  enabled = true,
} = {}) {
  const sel = selectivityPct / 100;
  const rowsScannedWithoutM = Number((rowsPerTableM * sel + (tablesCount - 1) * rowsPerTableM).toFixed(2));
  const rowsScannedWithM = Number((tablesCount * rowsPerTableM * sel).toFixed(2));
  const savedPct = Math.round((1 - rowsScannedWithM / Math.max(0.01, rowsScannedWithoutM)) * 100);
  return {
    enabled,
    scannedM: enabled ? rowsScannedWithM : rowsScannedWithoutM,
    inferredPredicates: enabled ? tablesCount - 1 : 0,
    savedPct: enabled ? savedPct : 0,
    note: enabled
      ? `Equivalence class propagates filter to ${tablesCount - 1} joined tables, cutting total scan rows from ${rowsScannedWithoutM}M to ${rowsScannedWithM}M (${savedPct}% saved).`
      : `Only the base table is filtered; ${tablesCount - 1} joined tables scan all ${(tablesCount - 1) * rowsPerTableM}M rows before the join.`,
  };
}
