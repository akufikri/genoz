use genoz_cortex::{Action, Config, Observation, ThermalLevel};

pub fn decide_renderer_actions(
    obs: &Observation,
    cfg: &Config,
    effective_thermal: ThermalLevel,
) -> Vec<Action> {
    let matches = &cfg.browser.process_match;
    let renderers: Vec<_> = obs
        .processes
        .iter()
        .filter(|p| {
            matches.iter().any(|m| p.cmdline.contains(m.as_str()))
                && p.cmdline.contains("--type=renderer")
        })
        .collect();

    let total_rss_mb: f64 = renderers
        .iter()
        .map(|p| p.rss_bytes as f64 / 1_048_576.0)
        .sum();

    let trigger = total_rss_mb >= cfg.browser.rss_total_warn_mb as f64
        || effective_thermal >= ThermalLevel::Serious;

    let mut actions = Vec::new();
    if trigger {
        for p in &renderers {
            if p.uid == obs.current_uid {
                actions.push(Action::SetNice {
                    pid: p.pid,
                    nice: cfg.browser.renderer_nice,
                });
            }
        }
    } else {
        for p in &renderers {
            if p.uid == obs.current_uid {
                actions.push(Action::RestoreNice { pid: p.pid });
            }
        }
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::*;
    use genoz_cortex::{MemorySample, ProcInfo};

    fn renderer(pid: i32, uid: u32, rss_mb: u64) -> ProcInfo {
        ProcInfo {
            pid,
            ppid: 1,
            uid,
            name: "Microsoft Edge Helper".into(),
            cmdline: format!(
                "/Applications/Microsoft Edge.app/Contents/Frameworks/Edge Helper --type=renderer --pid={}",
                pid
            ),
            rss_bytes: rss_mb * 1_048_576,
            cpu_pct: 1.0,
            nice: 0,
        }
    }

    fn other(pid: i32, uid: u32) -> ProcInfo {
        ProcInfo {
            pid,
            ppid: 1,
            uid,
            name: "Microsoft Edge".into(),
            cmdline: "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge".into(),
            rss_bytes: 900 * 1_048_576,
            cpu_pct: 1.0,
            nice: 0,
        }
    }

    fn obs(procs: Vec<ProcInfo>) -> Observation {
        Observation {
            ts_ms: 0,
            current_uid: 501,
            processes: procs,
            memory: MemorySample::default(),
            thermal: ThermalLevel::Nominal,
            on_ac: true,
            battery_pct: 100,
        }
    }

    #[test]
    fn two_renderers_over_threshold_set_nice() {
        let cfg = Config::default();
        let o = obs(vec![renderer(10, 501, 800), renderer(11, 501, 700)]);
        let actions = decide_renderer_actions(&o, &cfg, ThermalLevel::Nominal);
        assert_eq!(
            actions,
            vec![
                Action::SetNice {
                    pid: 10,
                    nice: cfg.browser.renderer_nice
                },
                Action::SetNice {
                    pid: 11,
                    nice: cfg.browser.renderer_nice
                },
            ]
        );
    }

    #[test]
    fn other_uid_excluded() {
        let cfg = Config::default();
        let o = obs(vec![renderer(10, 501, 800), renderer(11, 502, 800)]);
        let actions = decide_renderer_actions(&o, &cfg, ThermalLevel::Nominal);
        assert_eq!(
            actions,
            vec![Action::SetNice {
                pid: 10,
                nice: cfg.browser.renderer_nice
            }]
        );
    }

    #[test]
    fn serious_thermal_triggers_under_threshold() {
        let cfg = Config::default();
        let o = obs(vec![renderer(10, 501, 100)]);
        let actions = decide_renderer_actions(&o, &cfg, ThermalLevel::Serious);
        assert_eq!(
            actions,
            vec![Action::SetNice {
                pid: 10,
                nice: cfg.browser.renderer_nice
            }]
        );
    }

    #[test]
    fn under_threshold_restores_nice() {
        let cfg = Config::default();
        let o = obs(vec![renderer(10, 501, 100), other(20, 501)]);
        let actions = decide_renderer_actions(&o, &cfg, ThermalLevel::Nominal);
        assert_eq!(actions, vec![Action::RestoreNice { pid: 10 }]);
    }
}
