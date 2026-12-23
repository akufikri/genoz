use genoz_cortex::Observation;
use serde::Serialize;
use std::collections::BTreeMap;

pub fn classify(cmdline: &str) -> &'static str {
    if cmdline.contains("crashpad_handler") || cmdline.contains("crashpad-handler") {
        "crashpad"
    } else if cmdline.contains("--type=renderer") {
        "renderer"
    } else if cmdline.contains("--type=gpu-process") {
        "gpu"
    } else if cmdline.contains("--type=utility") {
        "utility"
    } else if cmdline.contains("Microsoft Edge") || cmdline.contains("Microsoft Edge Helper") {
        "browser"
    } else {
        "other"
    }
}

pub fn is_edge(cmdline: &str, matches: &[String]) -> bool {
    matches.iter().any(|m| cmdline.contains(m.as_str()))
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct KindGroup {
    pub count: usize,
    pub rss_mb: f64,
    pub cpu_pct: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TopProc {
    pub pid: i32,
    pub kind: String,
    pub rss_mb: f64,
    pub cpu_pct: f64,
    pub cmdline: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LensReport {
    pub seconds: u64,
    pub samples: u64,
    pub total_procs: usize,
    pub total_rss_mb: f64,
    pub avg_cpu_pct: f64,
    pub groups: BTreeMap<String, KindGroup>,
    pub top: Vec<TopProc>,
}

fn truncate_cmdline(s: &str) -> String {
    if s.chars().count() <= 120 {
        s.to_string()
    } else {
        s.chars().take(120).collect()
    }
}

pub fn audit_from_samples(samples: &[Observation]) -> LensReport {
    let matches = vec!["Microsoft Edge".to_string()];
    let n = samples.len();
    if n == 0 {
        return LensReport {
            seconds: 0,
            samples: 0,
            total_procs: 0,
            total_rss_mb: 0.0,
            avg_cpu_pct: 0.0,
            groups: BTreeMap::new(),
            top: Vec::new(),
        };
    }

    let mut sum_rss_mb = 0.0f64;
    let mut sum_cpu = 0.0f64;
    for sample in samples {
        let edge: Vec<_> = sample
            .processes
            .iter()
            .filter(|p| is_edge(&p.cmdline, &matches))
            .collect();
        sum_rss_mb += edge.iter().map(|p| p.rss_bytes as f64 / 1_048_576.0).sum::<f64>();
        sum_cpu += edge.iter().map(|p| p.cpu_pct as f64).sum::<f64>();
    }

    let last = samples.last().unwrap();
    let edge_last: Vec<_> = last
        .processes
        .iter()
        .filter(|p| is_edge(&p.cmdline, &matches))
        .collect();

    let mut groups: BTreeMap<String, KindGroup> = BTreeMap::new();
    for p in &edge_last {
        let kind = classify(&p.cmdline).to_string();
        let g = groups.entry(kind).or_default();
        g.count += 1;
        g.rss_mb += p.rss_bytes as f64 / 1_048_576.0;
        g.cpu_pct += p.cpu_pct as f64;
    }

    let mut sorted: Vec<_> = edge_last.clone();
    sorted.sort_by(|a, b| b.rss_bytes.cmp(&a.rss_bytes));
    let top: Vec<TopProc> = sorted
        .into_iter()
        .take(10)
        .map(|p| TopProc {
            pid: p.pid,
            kind: classify(&p.cmdline).to_string(),
            rss_mb: p.rss_bytes as f64 / 1_048_576.0,
            cpu_pct: p.cpu_pct as f64,
            cmdline: truncate_cmdline(&p.cmdline),
        })
        .collect();

    LensReport {
        seconds: (n as u64) / 2,
        samples: n as u64,
        total_procs: edge_last.len(),
        total_rss_mb: sum_rss_mb / n as f64,
        avg_cpu_pct: sum_cpu / n as f64,
        groups,
        top,
    }
}

pub fn audit(seconds: u64) -> LensReport {
    let count = (seconds.saturating_mul(2)).max(2) as usize;
    let mut samples = Vec::with_capacity(count);
    for i in 0..count {
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        if let Ok(obs) = genoz_pulse::sample() {
            samples.push(obs);
        }
    }
    let mut report = audit_from_samples(&samples);
    report.seconds = seconds;
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use genoz_cortex::{MemorySample, ProcInfo, ThermalLevel};

    fn proc(pid: i32, cmd: &str, rss_mb: u64, cpu: f32) -> ProcInfo {
        let first = cmd.split_whitespace().next().unwrap_or(cmd);
        ProcInfo {
            pid,
            ppid: 1,
            uid: 501,
            name: first.rsplit('/').next().unwrap_or(first).to_string(),
            cmdline: cmd.to_string(),
            rss_bytes: rss_mb * 1_048_576,
            cpu_pct: cpu,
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
    fn classify_edge_kinds() {
        assert_eq!(
            classify("/Applications/Microsoft Edge.app/Contents/Frameworks/Edge Framework.framework/Helpers/Microsoft Edge Helper (Renderer).app/Contents/MacOS/Microsoft Edge Helper (Renderer) --type=crashpad-handler"),
            "crashpad"
        );
        assert_eq!(
            classify("Microsoft Edge Helper (Aperitif Renderer).app/Contents/MacOS/Microsoft Edge Helper (Aperitif Renderer) --type=renderer --foo"),
            "renderer"
        );
        assert_eq!(classify("Microsoft Edge Helper --type=gpu-process"), "gpu");
        assert_eq!(classify("Microsoft Edge Helper --type=utility"), "utility");
        assert_eq!(classify("Microsoft Edge Helper"), "browser");
        assert_eq!(
            classify("Microsoft Edge Helper (Aperitif Renderer).app/Contents/MacOS/Microsoft Edge Helper (Aperitif Renderer)"),
            "browser"
        );
        assert_eq!(classify("/usr/bin/whatever"), "other");
    }

    #[test]
    fn audit_aggregates_edge_only() {
        let s1 = obs(vec![
            proc(
                10,
                "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
                100,
                1.0,
            ),
            proc(
                11,
                "Microsoft Edge Helper --type=renderer",
                200,
                2.0,
            ),
            proc(12, "/usr/libexec/mdworker_shared", 50, 5.0),
        ]);
        let s2 = obs(vec![
            proc(
                10,
                "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
                300,
                3.0,
            ),
            proc(
                11,
                "Microsoft Edge Helper --type=gpu-process",
                300,
                4.0,
            ),
        ]);
        let r = audit_from_samples(&[s1, s2]);
        assert_eq!(r.samples, 2);
        assert_eq!(r.total_procs, 2);
        assert!((r.total_rss_mb - 450.0).abs() < 1e-6);
        assert!((r.avg_cpu_pct - 5.0).abs() < 1e-6);
        assert_eq!(r.groups.len(), 2);
        assert_eq!(r.groups["browser"].count, 1);
        assert_eq!(r.groups["gpu"].count, 1);
        assert_eq!(r.top.len(), 2);
    }
}
