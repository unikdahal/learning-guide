// Pure pipeline copy-accounting model showing where true zero-copy holds vs where copies still happen.
export function zeroCopyTrace({
  compressed = false,
  useMmap = true,
  aligned = true,
  crossProcess = false,
  bufferMB = 64,
} = {}) {
  const mb = Math.max(1, Number(bufferMB));
  const stages = [
    {
      name: '1. Disk → OS Page Cache',
      zeroCopy: true,
      copiedMB: 0,
      note: 'DMA loads blocks into kernel page cache.',
    },
    {
      name: '2. Kernel → User Buffer',
      zeroCopy: useMmap,
      copiedMB: useMmap ? 0 : mb,
      note: useMmap ? 'mmap maps page-cache pages directly into process virtual address space.' : 'read() copies bytes from kernel page cache into user-space buffer.',
    },
    {
      name: '3. Decode / Decompress',
      zeroCopy: !compressed,
      copiedMB: compressed ? mb : 0,
      note: compressed ? 'Compressed/dictionary-encoded pages MUST be decompressed into new buffers (not zero-copy!).' : 'Uncompressed Arrow IPC buffers are already in execution layout.',
    },
    {
      name: '4. Alignment & Slice',
      zeroCopy: aligned,
      copiedMB: aligned ? 0 : mb,
      note: aligned ? 'A buffer aligned for its value type is wrapped as-is: (ptr, offset, len), zero copies.' : 'A buffer misaligned for its value type (e.g. Int64 at an odd address) must be copied into an aligned allocation.',
    },
    {
      name: '5. Handoff (FFI vs RPC)',
      zeroCopy: !crossProcess,
      copiedMB: crossProcess ? mb : 0,
      note: crossProcess ? 'Cross-machine/socket transfer copies bytes through NIC/kernel buffers.' : 'In-process Arrow C Data Interface passes struct ArrowArray pointer + release callback (0 bytes copied).',
    },
  ];
  const totalCopiedMB = stages.reduce((acc, s) => acc + s.copiedMB, 0);
  const zeroCopyStages = stages.filter((s) => s.zeroCopy).length;
  return { stages, totalCopiedMB, zeroCopyStages, totalStages: stages.length, trulyZeroCopy: totalCopiedMB === 0 };
}
