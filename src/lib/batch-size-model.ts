// Analytical teaching model, not a benchmark or a cache simulator.
export const batchSizes = [256, 512, 1024, 2048, 4096, 8192, 16384, 32768];
export const rows = 65536;
export function estimate(batch: number, width: number, cacheKiB: number, overhead: number) {
  const bytes = batch * width;
  const cache = cacheKiB * 1024;
  const excess = Math.max(0, 1 - cache / bytes);
  const ns = 4 + overhead / batch + 4 * excess;
  return { batch, calls: Math.ceil(rows / batch), kib: bytes / 1024, excess, ns, rate: 1000 / ns };
}
