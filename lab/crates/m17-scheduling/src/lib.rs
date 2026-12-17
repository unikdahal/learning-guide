//! Module 17: DAG scheduling, locality, speculation, lineage retry, and admission control.

use std::collections::{HashMap, HashSet};

/// Given stage dependencies `deps[stage] = [upstream_stages...]`, returns stages
/// grouped into topological execution waves where all stages in a wave can run concurrently.
pub fn schedule_dag_waves(deps: &HashMap<usize, Vec<usize>>) -> Vec<Vec<usize>> {
    let mut completed: HashSet<usize> = HashSet::new();
    let mut waves: Vec<Vec<usize>> = Vec::new();
    let total = deps.len();

    while completed.len() < total {
        let mut ready: Vec<usize> = deps
            .iter()
            .filter(|(stage, upstreams)| {
                !completed.contains(stage) && upstreams.iter().all(|u| completed.contains(u))
            })
            .map(|(&stage, _)| stage)
            .collect();
        ready.sort_unstable();
        assert!(!ready.is_empty(), "cycle detected in stage DAG");
        for &s in &ready {
            completed.insert(s);
        }
        waves.push(ready);
    }
    waves
}

/// Identifies running tasks eligible for speculative backup copies once at least
/// `quantile` fraction of tasks have finished and a running task exceeds
/// `median_ms * multiplier`.
pub fn detect_speculative_tasks(
    completed_ms: &[u64],
    running_ms: &[(usize, u64)],
    min_completed_fraction: f64,
    multiplier: f64,
) -> Vec<usize> {
    let total = completed_ms.len() + running_ms.len();
    if total == 0 || completed_ms.is_empty() {
        return Vec::new();
    }
    if (completed_ms.len() as f64) / (total as f64) < min_completed_fraction {
        return Vec::new();
    }
    let mut sorted = completed_ms.to_vec();
    sorted.sort_unstable();
    let median = sorted[sorted.len() / 2];
    let threshold = ((median as f64) * multiplier).ceil() as u64;

    running_ms
        .iter()
        .filter_map(|&(tid, elapsed)| if elapsed > threshold { Some(tid) } else { None })
        .collect()
}

/// Decides which map task IDs must re-run on Stage Attempt 1 after some executors
/// died. Deterministic stages skip already-completed surviving map outputs;
/// nondeterministic stages must re-run all `0..total_maps`.
pub fn maps_to_rerun(
    total_maps: usize,
    surviving_completed: &HashSet<usize>,
    deterministic: bool,
) -> Vec<usize> {
    if !deterministic {
        return (0..total_maps).collect();
    }
    (0..total_maps)
        .filter(|m| !surviving_completed.contains(m))
        .collect()
}

/// Simple memory-based admission controller: admits queued `(query_id, mem_gb)`
/// requests in FIFO order while total reserved memory stays within `cluster_mem_gb`.
pub fn admit_queries(queue: &[(usize, u64)], cluster_mem_gb: u64) -> (Vec<usize>, Vec<usize>) {
    let mut used = 0u64;
    let mut admitted = Vec::new();
    let mut waiting = Vec::new();
    for &(qid, req) in queue {
        if used.saturating_add(req) <= cluster_mem_gb {
            used += req;
            admitted.push(qid);
        } else {
            waiting.push(qid);
        }
    }
    (admitted, waiting)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dag_waves_schedule_leaves_first() {
        let mut deps = HashMap::new();
        deps.insert(0, vec![]);
        deps.insert(1, vec![]);
        deps.insert(2, vec![0, 1]);
        deps.insert(3, vec![2]);
        assert_eq!(
            schedule_dag_waves(&deps),
            vec![vec![0, 1], vec![2], vec![3]]
        );
    }

    #[test]
    fn speculative_detector_flags_only_slow_stragglers() {
        let done = [100, 110, 95, 105, 100, 98, 102, 108]; // 8/10 = 80%
        let running = [(8, 120), (9, 250)];
        let flagged = detect_speculative_tasks(&done, &running, 0.75, 1.5);
        assert_eq!(flagged, vec![9]);
    }

    #[test]
    fn deterministic_attempt_reuses_surviving_maps() {
        let surviving: HashSet<usize> = [0, 1, 3].into_iter().collect();
        assert_eq!(maps_to_rerun(5, &surviving, true), vec![2, 4]);
        assert_eq!(maps_to_rerun(5, &surviving, false), vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn admission_controller_respects_memory_cap() {
        let q = [(1, 128), (2, 128), (3, 256), (4, 128)];
        let (ok, wait) = admit_queries(&q, 512);
        assert_eq!(ok, vec![1, 2, 3]);
        assert_eq!(wait, vec![4]);
    }
}
