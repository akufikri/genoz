use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThermalLevel {
    Nominal,
    Fair,
    Serious,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemoryLevel {
    Normal,
    Warn,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcInfo {
    pub pid: i32,
    pub ppid: i32,
    pub uid: u32,
    pub name: String,
    pub cmdline: String,
    pub rss_bytes: u64,
    pub cpu_pct: f32,
    pub nice: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemorySample {
    pub free_pct: f32,
    pub compressor_pages: u64,
    pub swap_used_mb: f64,
    pub swapins: u64,
    pub swapouts: u64,
    pub pageins: u64,
    pub pageouts: u64,
    pub compressions: u64,
    pub decompressions: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Observation {
    pub ts_ms: u64,
    pub current_uid: u32,
    pub processes: Vec<ProcInfo>,
    pub memory: MemorySample,
    pub thermal: ThermalLevel,
    pub on_ac: bool,
    pub battery_pct: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: GeneralConfig,
    pub background: BackgroundConfig,
    pub memory: MemoryConfig,
    pub thermal: ThermalConfig,
    pub browser: BrowserConfig,
    pub wrapper: WrapperConfig,
    pub services: ServicesConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            general: GeneralConfig::default(),
            background: BackgroundConfig::default(),
            memory: MemoryConfig::default(),
            thermal: ThermalConfig::default(),
            browser: BrowserConfig::default(),
            wrapper: WrapperConfig::default(),
            services: ServicesConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    pub poll_ms: u64,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self { poll_ms: 500 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BackgroundConfig {
    pub names: Vec<String>,
    pub duty_cycle_names: Vec<String>,
    pub nice: i32,
    pub max_bg_cores: f32,
}

impl Default for BackgroundConfig {
    fn default() -> Self {
        Self {
            names: vec![
                "mdworker_shared".into(),
                "mds".into(),
                "mds_stores".into(),
                "backupd".into(),
            ],
            duty_cycle_names: vec!["mdworker_shared".into()],
            nice: 15,
            max_bg_cores: 1.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MemoryConfig {
    pub free_warn_pct: f32,
    pub compressor_pages_warn: u64,
    pub compressor_pages_critical: u64,
}

impl Default for MemoryConfig {
    fn default() -> Self {
        Self {
            free_warn_pct: 30.0,
            compressor_pages_warn: 120000,
            compressor_pages_critical: 160000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ThermalConfig {
    pub serious_bg_core_cap: f32,
    pub exit_hysteresis_s: u64,
}

impl Default for ThermalConfig {
    fn default() -> Self {
        Self {
            serious_bg_core_cap: 0.5,
            exit_hysteresis_s: 60,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserConfig {
    pub process_match: Vec<String>,
    pub rss_total_warn_mb: u64,
    pub renderer_nice: i32,
}

impl Default for BrowserConfig {
    fn default() -> Self {
        Self {
            process_match: vec!["Microsoft Edge".into()],
            rss_total_warn_mb: 1500,
            renderer_nice: 10,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WrapperConfig {
    pub nice: i32,
}

impl Default for WrapperConfig {
    fn default() -> Self {
        Self { nice: 10 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ServicesConfig {
    pub stop: Vec<String>,
}

impl Default for ServicesConfig {
    fn default() -> Self {
        Self {
            stop: vec!["mariadb".into(), "postgresql@15".into(), "redis".into()],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    SetNice { pid: i32, nice: i32 },
    RestoreNice { pid: i32 },
    DutyCycle { pid: i32, duty_percent: u8 },
    RestoreDuty { pid: i32 },
}

/// Pure policy decision for background processes.
/// `managed_duty` is the set of pids previously under duty-cycle control, so that
/// `RestoreDuty` can be emitted for pids that dropped out of selection.
pub fn decide(
    obs: &Observation,
    cfg: &Config,
    effective_thermal: ThermalLevel,
    mem_level: MemoryLevel,
) -> Vec<Action> {
    decide_with_managed(obs, cfg, effective_thermal, mem_level, &[])
}

pub fn decide_with_managed(
    obs: &Observation,
    cfg: &Config,
    effective_thermal: ThermalLevel,
    mem_level: MemoryLevel,
    managed_duty: &[i32],
) -> Vec<Action> {
    let selected: Vec<&ProcInfo> = obs
        .processes
        .iter()
        .filter(|p| p.uid == obs.current_uid && cfg.background.names.iter().any(|n| n == &p.name))
        .collect();

    let mut actions = Vec::new();
    for p in &selected {
        actions.push(Action::SetNice {
            pid: p.pid,
            nice: cfg.background.nice,
        });
    }

    let bg_cores: f32 = selected.iter().map(|p| p.cpu_pct).sum::<f32>() / 100.0;
    let cap_cores = if effective_thermal >= ThermalLevel::Serious {
        cfg.thermal.serious_bg_core_cap
    } else {
        cfg.background.max_bg_cores
    };
    let mut duty = if bg_cores > cap_cores {
        ((cap_cores / bg_cores) * 100.0).floor().clamp(20.0, 100.0) as u8
    } else {
        100
    };
    if mem_level == MemoryLevel::Warn {
        duty = duty.min(40);
    } else if mem_level == MemoryLevel::Critical {
        duty = duty.min(25);
    }

    for p in &selected {
        if cfg.background.duty_cycle_names.iter().any(|n| n == &p.name) {
            actions.push(Action::DutyCycle {
                pid: p.pid,
                duty_percent: duty,
            });
        }
    }

    let selected_pids: Vec<i32> = selected
        .iter()
        .filter(|p| cfg.background.duty_cycle_names.iter().any(|n| n == &p.name))
        .map(|p| p.pid)
        .collect();
    for pid in managed_duty {
        if !selected_pids.contains(pid) {
            actions.push(Action::RestoreDuty { pid: *pid });
        }
    }

    actions
}

/// Keep only actions targeting pids present in the observation owned by the user.
/// Useful for summarizing in logs.
pub fn action_summary(actions: &[Action]) -> HashMap<&'static str, usize> {
    let mut m = HashMap::new();
    for a in actions {
        let k = match a {
            Action::SetNice { .. } => "set_nice",
            Action::RestoreNice { .. } => "restore_nice",
            Action::DutyCycle { .. } => "duty_cycle",
            Action::RestoreDuty { .. } => "restore_duty",
        };
        *m.entry(k).or_insert(0) += 1;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: i32, uid: u32, name: &str, cpu: f32) -> ProcInfo {
        ProcInfo {
            pid,
            ppid: 1,
            uid,
            name: name.into(),
            cmdline: name.into(),
            rss_bytes: 0,
            cpu_pct: cpu,
            nice: 0,
        }
    }

    fn obs(procs: Vec<ProcInfo>) -> Observation {
        Observation {
            ts_ms: 1_000,
            current_uid: 501,
            processes: procs,
            memory: MemorySample::default(),
            thermal: ThermalLevel::Nominal,
            on_ac: true,
            battery_pct: 100,
        }
    }

    #[test]
    fn duty_66_for_150_pct_cap_1() {
        let o = obs(vec![proc(10, 501, "mdworker_shared", 150.0)]);
        let cfg = Config::default();
        let actions = decide(&o, &cfg, ThermalLevel::Nominal, MemoryLevel::Normal);
        assert!(actions.contains(&Action::SetNice { pid: 10, nice: 15 }));
        assert!(actions.contains(&Action::DutyCycle {
            pid: 10,
            duty_percent: 66
        }));
    }

    #[test]
    fn root_mdworker_ignored() {
        let o = obs(vec![proc(11, 0, "mdworker_shared", 150.0)]);
        let cfg = Config::default();
        let actions = decide(&o, &cfg, ThermalLevel::Nominal, MemoryLevel::Normal);
        assert!(actions.is_empty());
    }

    #[test]
    fn serious_thermal_cap_half_core() {
        // cap 0.5 / 1.5 = 33%
        let o = obs(vec![proc(12, 501, "mdworker_shared", 150.0)]);
        let cfg = Config::default();
        let actions = decide(&o, &cfg, ThermalLevel::Serious, MemoryLevel::Normal);
        assert!(actions.contains(&Action::DutyCycle {
            pid: 12,
            duty_percent: 33
        }));
    }

    #[test]
    fn memory_warn_caps_duty_40() {
        let o = obs(vec![proc(13, 501, "mdworker_shared", 150.0)]);
        let cfg = Config::default();
        let actions = decide(&o, &cfg, ThermalLevel::Nominal, MemoryLevel::Warn);
        assert!(actions.contains(&Action::DutyCycle {
            pid: 13,
            duty_percent: 40
        }));
    }

    #[test]
    fn memory_critical_caps_duty_25() {
        let o = obs(vec![proc(13, 501, "mdworker_shared", 150.0)]);
        let cfg = Config::default();
        let actions = decide(&o, &cfg, ThermalLevel::Nominal, MemoryLevel::Critical);
        assert!(actions.contains(&Action::DutyCycle {
            pid: 13,
            duty_percent: 25
        }));
    }

    #[test]
    fn other_bg_name_only_setnice() {
        let o = obs(vec![proc(14, 501, "mds", 300.0)]);
        let cfg = Config::default();
        let actions = decide(&o, &cfg, ThermalLevel::Nominal, MemoryLevel::Normal);
        assert_eq!(actions, vec![Action::SetNice { pid: 14, nice: 15 }]);
    }

    #[test]
    fn restore_duty_for_unselected_managed_pid() {
        let o = obs(vec![proc(15, 501, "mds", 10.0)]);
        let cfg = Config::default();
        let actions = decide_with_managed(&o, &cfg, ThermalLevel::Nominal, MemoryLevel::Normal, &[99]);
        assert!(actions.contains(&Action::RestoreDuty { pid: 99 }));
    }

    #[test]
    fn duty_full_when_under_cap() {
        let o = obs(vec![proc(16, 501, "mdworker_shared", 50.0)]);
        let cfg = Config::default();
        let actions = decide(&o, &cfg, ThermalLevel::Nominal, MemoryLevel::Normal);
        assert!(actions.contains(&Action::DutyCycle {
            pid: 16,
            duty_percent: 100
        }));
    }
}
