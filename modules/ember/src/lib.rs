use genoz_cortex::ThermalLevel;

#[derive(Debug, Default, Clone)]
pub struct ThermalGuard {
    high: bool,
    last_high_ms: Option<u64>,
}

impl ThermalGuard {
    pub fn update(&mut self, level: ThermalLevel, now_ms: u64, hysteresis_s: u64) -> ThermalLevel {
        if level >= ThermalLevel::Serious {
            self.high = true;
            self.last_high_ms = Some(now_ms);
            return level;
        }
        if self.high && level <= ThermalLevel::Fair {
            let elapsed = now_ms.saturating_sub(self.last_high_ms.unwrap_or(0));
            if elapsed < hysteresis_s.saturating_mul(1000) {
                return ThermalLevel::Serious;
            }
            self.high = false;
            return level;
        }
        if level <= ThermalLevel::Fair {
            self.high = false;
        }
        level
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enters_serious() {
        let mut g = ThermalGuard::default();
        assert_eq!(
            g.update(ThermalLevel::Serious, 1000, 60),
            ThermalLevel::Serious
        );
    }

    #[test]
    fn holds_during_hysteresis() {
        let mut g = ThermalGuard::default();
        g.update(ThermalLevel::Serious, 10_000, 60);
        assert_eq!(
            g.update(ThermalLevel::Fair, 20_000, 60),
            ThermalLevel::Serious
        );
        assert_eq!(
            g.update(ThermalLevel::Nominal, 69_999, 60),
            ThermalLevel::Serious
        );
    }

    #[test]
    fn releases_after_hysteresis() {
        let mut g = ThermalGuard::default();
        g.update(ThermalLevel::Serious, 10_000, 60);
        assert_eq!(g.update(ThermalLevel::Fair, 70_000, 60), ThermalLevel::Fair);
        assert_eq!(
            g.update(ThermalLevel::Nominal, 71_000, 60),
            ThermalLevel::Nominal
        );
    }

    #[test]
    fn critical_passes_through() {
        let mut g = ThermalGuard::default();
        assert_eq!(
            g.update(ThermalLevel::Critical, 1000, 60),
            ThermalLevel::Critical
        );
        assert_eq!(
            g.update(ThermalLevel::Fair, 2000, 60),
            ThermalLevel::Serious
        );
    }

    #[test]
    fn nominal_never_triggers() {
        let mut g = ThermalGuard::default();
        for t in [0u64, 500, 1000, 5000] {
            assert_eq!(
                g.update(ThermalLevel::Nominal, t, 60),
                ThermalLevel::Nominal
            );
        }
    }
}
