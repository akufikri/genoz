use genoz_cortex::{MemoryConfig, MemoryLevel, MemorySample};
use serde::{Deserialize, Serialize};

pub fn level(mem: &MemorySample, cfg: &MemoryConfig) -> MemoryLevel {
    if mem.free_pct < 20.0 || mem.compressor_pages >= cfg.compressor_pages_critical {
        MemoryLevel::Critical
    } else if mem.free_pct < cfg.free_warn_pct
        || mem.compressor_pages >= cfg.compressor_pages_warn
    {
        MemoryLevel::Warn
    } else {
        MemoryLevel::Normal
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MemoryRates {
    pub pageins_per_s: f64,
    pub pageouts_per_s: f64,
    pub compressions_per_s: f64,
    pub decompressions_per_s: f64,
}

pub fn rates(prev: &MemorySample, cur: &MemorySample, dt_ms: u64) -> MemoryRates {
    if dt_ms == 0 {
        return MemoryRates {
            pageins_per_s: 0.0,
            pageouts_per_s: 0.0,
            compressions_per_s: 0.0,
            decompressions_per_s: 0.0,
        };
    }
    let secs = dt_ms as f64 / 1000.0;
    MemoryRates {
        pageins_per_s: cur.pageins.saturating_sub(prev.pageins) as f64 / secs,
        pageouts_per_s: cur.pageouts.saturating_sub(prev.pageouts) as f64 / secs,
        compressions_per_s: cur.compressions.saturating_sub(prev.compressions) as f64 / secs,
        decompressions_per_s: cur.decompressions.saturating_sub(prev.decompressions) as f64 / secs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(free: f32, comp: u64) -> MemorySample {
        MemorySample {
            free_pct: free,
            compressor_pages: comp,
            ..Default::default()
        }
    }

    #[test]
    fn levels_from_free_and_compressor() {
        let cfg = MemoryConfig::default();
        assert_eq!(level(&sample(50.0, 1000), &cfg), MemoryLevel::Normal);
        assert_eq!(level(&sample(25.0, 1000), &cfg), MemoryLevel::Warn);
        assert_eq!(level(&sample(10.0, 1000), &cfg), MemoryLevel::Critical);
        assert_eq!(
            level(&sample(50.0, cfg.compressor_pages_warn), &cfg),
            MemoryLevel::Warn
        );
        assert_eq!(
            level(&sample(50.0, cfg.compressor_pages_critical), &cfg),
            MemoryLevel::Critical
        );
    }

    #[test]
    fn rates_compute_per_second() {
        let prev = MemorySample {
            pageins: 100,
            pageouts: 10,
            compressions: 50,
            decompressions: 20,
            ..Default::default()
        };
        let cur = MemorySample {
            pageins: 300,
            pageouts: 20,
            compressions: 100,
            decompressions: 40,
            ..Default::default()
        };
        let r = rates(&prev, &cur, 2000);
        assert!((r.pageins_per_s - 100.0).abs() < 1e-9);
        assert!((r.pageouts_per_s - 5.0).abs() < 1e-9);
        assert!((r.compressions_per_s - 25.0).abs() < 1e-9);
        assert!((r.decompressions_per_s - 10.0).abs() < 1e-9);
    }

    #[test]
    fn rates_zero_dt_is_zero() {
        let prev = MemorySample {
            pageins: 100,
            ..Default::default()
        };
        let cur = MemorySample {
            pageins: 200,
            ..Default::default()
        };
        let r = rates(&prev, &cur, 0);
        assert_eq!(r.pageins_per_s, 0.0);
        assert_eq!(r.pageouts_per_s, 0.0);
    }
}
