//! Module 21: Performance engineering — benchmark statistics, TMA classification, CI regression gates.

/// Computes mean and sample standard deviation.
pub fn mean_and_stdev(samples: &[f64]) -> (f64, f64) {
    assert!(samples.len() >= 2, "need at least 2 samples");
    let n = samples.len() as f64;
    let mean = samples.iter().sum::<f64>() / n;
    let var = samples.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0);
    (mean, var.sqrt())
}

/// Welch's t-statistic comparing baseline `a` vs candidate `b`.
pub fn welch_t_stat(a: &[f64], b: &[f64]) -> f64 {
    let (ma, sa) = mean_and_stdev(a);
    let (mb, sb) = mean_and_stdev(b);
    let se = ((sa * sa) / a.len() as f64 + (sb * sb) / b.len() as f64).sqrt();
    if se == 0.0 { 0.0 } else { (ma - mb).abs() / se }
}

/// Top-Down Microarchitecture Analysis (TMA) primary bottleneck classifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TmaCategory {
    Retiring,
    BackendBound,
    FrontendBound,
    BadSpeculation,
}

pub fn classify_tma(retiring: f64, backend: f64, frontend: f64, bad_spec: f64) -> TmaCategory {
    let slots = [
        (retiring, TmaCategory::Retiring),
        (backend, TmaCategory::BackendBound),
        (frontend, TmaCategory::FrontendBound),
        (bad_spec, TmaCategory::BadSpeculation),
    ];
    slots
        .into_iter()
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, c)| c)
        .unwrap()
}

/// Returns true only when candidate regression exceeds `2.0 * ci_noise_pct` AND is statistically significant.
pub fn should_alert_regression(baseline: &[f64], candidate: &[f64], ci_noise_pct: f64) -> bool {
    let (ma, _) = mean_and_stdev(baseline);
    let (mb, _) = mean_and_stdev(candidate);
    let delta_pct = ((mb - ma) / ma) * 100.0;
    delta_pct > (2.0 * ci_noise_pct) && welch_t_stat(baseline, candidate) >= 2.1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regression_gate_ignores_noise_and_catches_real_slowdown() {
        let base = [100.0, 101.0, 99.0, 100.5, 99.5, 100.2];
        let noisy = [102.0, 101.5, 100.5, 102.5, 101.0, 101.8];
        let regressed = [115.0, 116.2, 114.8, 115.5, 116.0, 115.1];
        assert!(!should_alert_regression(&base, &noisy, 3.0));
        assert!(should_alert_regression(&base, &regressed, 3.0));
    }

    #[test]
    fn tma_identifies_backend_bound_hash_probe() {
        assert_eq!(
            classify_tma(24.0, 56.0, 11.0, 9.0),
            TmaCategory::BackendBound
        );
    }
}
