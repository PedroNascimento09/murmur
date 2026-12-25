// SPDX-License-Identifier: AGPL-3.0-only
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

const CAPACITY: usize = 64;
const NAMES: [&str; 8] = [
    "stt_ms",
    "cleanup_ms",
    "total_ms",
    "reflex_ms",
    "uia_ms",
    "ocr_ms",
    "llm_ttft_ms",
    "context_ms",
];

struct Rings {
    samples: [VecDeque<u64>; 8],
}

static RINGS: Mutex<Rings> = Mutex::new(Rings {
    samples: [const { VecDeque::new() }; 8],
});
static DHASH_SKIPS: AtomicU64 = AtomicU64::new(0);

pub fn dhash_skip() {
    DHASH_SKIPS.fetch_add(1, Ordering::Relaxed);
}

pub fn record(name: &str, ms: u64) {
    let Some(index) = NAMES.iter().position(|known| *known == name) else {
        return;
    };
    if let Ok(mut guard) = RINGS.lock() {
        let ring = &mut guard.samples[index];
        if ring.len() == CAPACITY {
            ring.pop_front();
        }
        ring.push_back(ms);
    }
}

pub fn reset(name: &str) {
    let Some(index) = NAMES.iter().position(|known| *known == name) else {
        return;
    };
    if let Ok(mut guard) = RINGS.lock() {
        guard.samples[index].clear();
    }
}

fn percentile(sorted: &[u64], fraction: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let position = fraction.clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
    let lower = position.floor() as usize;
    let upper = position.ceil() as usize;
    if lower == upper {
        return sorted[lower.min(sorted.len() - 1)];
    }
    let low = sorted[lower.min(sorted.len() - 1)] as f64;
    let high = sorted[upper.min(sorted.len() - 1)] as f64;
    (low + (high - low) * (position - lower as f64)).round() as u64
}

fn percentiles(samples: &[u64]) -> (u64, u64) {
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    (percentile(&sorted, 0.50), percentile(&sorted, 0.95))
}

fn dxgi_mode() -> &'static str {
    let status = crate::eyes::status();
    let mode = status["mode"].as_str().unwrap_or("off");
    let source = status["last"]["source"].as_str().unwrap_or(mode);
    match source {
        "dxgi" => "duplication",
        "gdi" => "gdi_fallback",
        _ => "idle",
    }
}

pub fn snapshot() -> serde_json::Value {
    let held: Vec<(String, Vec<u64>)> = match RINGS.lock() {
        Ok(guard) => NAMES
            .iter()
            .enumerate()
            .map(|(index, name)| {
                (
                    (*name).to_string(),
                    guard.samples[index].iter().copied().collect(),
                )
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    let mut out = serde_json::Map::new();
    for (name, samples) in held {
        let (p50, p95) = percentiles(&samples);
        let (min, max) = match (samples.iter().min(), samples.iter().max()) {
            (Some(low), Some(high)) => (*low, *high),
            _ => (0, 0),
        };
        let mean = if samples.is_empty() {
            0
        } else {
            samples.iter().sum::<u64>() / samples.len() as u64
        };
        out.insert(
            name,
            serde_json::json!({
                "count": samples.len(),
                "p50": p50,
                "p95": p95,
                "min": min,
                "max": max,
                "mean": mean,
            }),
        );
    }
    out.insert(
        "dhash_skips".to_string(),
        serde_json::json!(DHASH_SKIPS.load(Ordering::Relaxed)),
    );
    out.insert("dxgi_mode".to_string(), serde_json::json!(dxgi_mode()));
    serde_json::Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::{percentile, percentiles};

    #[test]
    fn percentiles_report_real_p50_and_p95() {
        assert_eq!(percentiles(&[]), (0, 0));
        let samples = [12u64, 40, 5, 30, 10, 20];
        let mut sorted = samples.to_vec();
        sorted.sort_unstable();
        assert_eq!(percentile(&sorted, 0.50), 16);
        assert_eq!(percentile(&sorted, 0.95), 38);
        assert_eq!(percentiles(&samples), (16, 38));
        assert_eq!(percentiles(&[7]), (7, 7));
        assert_eq!(percentile(&sorted, 0.0), 5);
        assert_eq!(percentile(&sorted, 1.0), 40);
    }

    #[test]
    fn snapshot_lists_every_subsystem_and_dxgi_mode() {
        super::record("stt_ms", 10);
        super::record("stt_ms", 30);
        super::record("unknown", 99);
        let snap = super::snapshot();
        for name in [
            "stt_ms",
            "cleanup_ms",
            "total_ms",
            "reflex_ms",
            "uia_ms",
            "ocr_ms",
            "llm_ttft_ms",
            "context_ms",
            "dxgi_mode",
            "dhash_skips",
        ] {
            assert!(snap.get(name).is_some(), "missing {name}");
        }
        assert!(snap["stt_ms"]["p50"].as_u64().is_some());
        assert!(snap["stt_ms"]["p95"].as_u64().is_some());
        assert_eq!(snap["stt_ms"]["min"], 10);
        assert_eq!(snap["stt_ms"]["max"], 30);
        assert_eq!(snap["stt_ms"]["mean"], 20);
        let mode = snap["dxgi_mode"].as_str().unwrap_or("");
        assert!(matches!(mode, "duplication" | "gdi_fallback" | "idle"));
    }
}
