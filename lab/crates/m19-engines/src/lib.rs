//! Module 19: Real-world query engines — Umbra German Strings & native/JVM fallback boundaries.

/// Fixed 16-byte Umbra-style "German String" representation.
/// Strings <= 12 bytes are stored completely inline (0 pointer chases);
/// longer strings store length + 4-byte prefix + pointer/offset for fast inequality rejection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GermanString {
    len: u32,
    prefix: [u8; 4],
    tail_or_heap: Tail,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tail {
    Inline([u8; 8]),
    Heap(Vec<u8>),
}

impl GermanString {
    pub fn from_bytes(s: &[u8]) -> Self {
        let len = s.len() as u32;
        let mut prefix = [0u8; 4];
        for (i, &b) in s.iter().take(4).enumerate() {
            prefix[i] = b;
        }
        if s.len() <= 12 {
            let mut inline = [0u8; 8];
            for (i, &b) in s.iter().skip(4).enumerate() {
                inline[i] = b;
            }
            Self {
                len,
                prefix,
                tail_or_heap: Tail::Inline(inline),
            }
        } else {
            Self {
                len,
                prefix,
                tail_or_heap: Tail::Heap(s.to_vec()),
            }
        }
    }

    pub fn is_inlined(&self) -> bool {
        matches!(self.tail_or_heap, Tail::Inline(_))
    }

    /// Fast equality check: compares length and 4-byte prefix before touching heap.
    /// Returns `(is_equal, touched_heap)`.
    pub fn fast_eq(&self, other: &Self) -> (bool, bool) {
        if self.len != other.len || self.prefix != other.prefix {
            return (false, false);
        }
        match (&self.tail_or_heap, &other.tail_or_heap) {
            (Tail::Inline(a), Tail::Inline(b)) => (a == b, false),
            (Tail::Heap(a), Tail::Heap(b)) => (a == b, true),
            _ => (false, false),
        }
    }
}

/// Estimates end-to-end speedup for a hybrid JVM/native accelerator (Comet / Gluten)
/// given native operator fraction and number of Columnar-to-Row fallback transitions.
pub fn hybrid_accelerator_speedup(
    native_fraction: f64,
    native_kernel_speedup: f64,
    fallback_transitions: usize,
    transition_overhead_fraction: f64,
) -> f64 {
    let f = native_fraction.clamp(0.0, 1.0);
    let exec_time = (1.0 - f)
        + (f / native_kernel_speedup.max(1.0))
        + (fallback_transitions as f64 * transition_overhead_fraction);
    1.0 / exec_time.max(0.01)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn german_string_inlines_short_and_rejects_prefix_without_heap() {
        let short = GermanString::from_bytes(b"clickhouse");
        assert!(short.is_inlined());

        let long_a = GermanString::from_bytes(b"apache_datafusion_comet");
        let long_b = GermanString::from_bytes(b"velox_gluten_accelerator");
        assert!(!long_a.is_inlined());
        let (eq, touched_heap) = long_a.fast_eq(&long_b);
        assert!(!eq);
        assert!(
            !touched_heap,
            "prefix mismatch must reject without touching heap"
        );

        let long_c = GermanString::from_bytes(b"apache_datafusion_comet");
        let (eq2, touched_heap2) = long_a.fast_eq(&long_c);
        assert!(eq2);
        assert!(touched_heap2);
    }

    #[test]
    fn hybrid_accelerator_penalizes_excessive_fallbacks() {
        let fast = hybrid_accelerator_speedup(0.90, 4.0, 1, 0.04);
        let thrashing = hybrid_accelerator_speedup(0.90, 4.0, 12, 0.04);
        assert!(fast > 2.5);
        assert!(thrashing < 1.3);
    }
}
