use genoz_cortex::{Action, Config, Observation};
use std::collections::{HashMap, HashSet};
use std::io;

pub const DUTY_ALLOWED_NAME: &str = "mdworker_shared";

pub trait SignalSink {
    fn stop(&self, pid: i32) -> Result<(), String>;
    fn cont(&self, pid: i32) -> Result<(), String>;
    fn verify(&self, pid: i32, uid: u32, allowed: &[String]) -> bool;
}

pub struct RealSignals;

impl SignalSink for RealSignals {
    fn stop(&self, pid: i32) -> Result<(), String> {
        signal(pid, libc::SIGSTOP, "SIGSTOP")
    }

    fn cont(&self, pid: i32) -> Result<(), String> {
        signal(pid, libc::SIGCONT, "SIGCONT")
    }

    fn verify(&self, pid: i32, uid: u32, allowed: &[String]) -> bool {
        verify_user_process(pid, uid, allowed)
    }
}

fn signal(pid: i32, sig: libc::c_int, name: &str) -> Result<(), String> {
    let rc = unsafe { libc::kill(pid, sig) };
    if rc == 0 {
        Ok(())
    } else {
        let e = io::Error::last_os_error();
        let code = e.raw_os_error().unwrap_or(-1);
        Err(format!("kill {} errno {}: {}", name, code, e))
    }
}

fn basename(s: &str) -> &str {
    s.rsplit('/').next().unwrap_or(s)
}

pub fn verify_user_process(pid: i32, uid: u32, allowed: &[String]) -> bool {
    if pid <= 1 || uid == 0 {
        return false;
    }
    let Ok(out) = std::process::Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "uid=,comm="])
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let Some(line) = text.lines().next() else {
        return false;
    };
    let line = line.trim();
    let mut parts = line.splitn(2, char::is_whitespace);
    let Some(uid_s) = parts.next() else {
        return false;
    };
    let Some(comm) = parts.next() else {
        return false;
    };
    let Ok(parsed_uid) = uid_s.parse::<u32>() else {
        return false;
    };
    if parsed_uid != uid {
        return false;
    }
    let comm_base = basename(comm.trim());
    if comm_base != DUTY_ALLOWED_NAME {
        return false;
    }
    allowed
        .iter()
        .any(|a| basename(a) == DUTY_ALLOWED_NAME)
}

pub fn try_set_nice(pid: i32, nice: i32) -> Result<(), String> {
    let rc = unsafe { libc::setpriority(libc::PRIO_PROCESS, pid as u32, nice) };
    if rc == 0 {
        Ok(())
    } else {
        let e = io::Error::last_os_error();
        let code = e.raw_os_error().unwrap_or(-1);
        Err(format!("errno {}: {}", code, e))
    }
}

#[derive(Default)]
pub struct TempoController {
    original_nice: HashMap<i32, i32>,
    duty: HashMap<i32, u8>,
    phase: u8,
    stopped: HashSet<i32>,
    stopped_uid: HashMap<i32, u32>,
    pub effective: bool,
}

fn uid_of(obs: &Observation, pid: i32) -> Option<u32> {
    obs.processes.iter().find(|p| p.pid == pid).map(|p| p.uid)
}

fn duty_cfg_allows_mdworker(cfg: &Config) -> bool {
    cfg.background
        .duty_cycle_names
        .iter()
        .any(|n| basename(n) == DUTY_ALLOWED_NAME)
}

fn duty_target_allowed(
    proc_info: &genoz_cortex::ProcInfo,
    obs: &Observation,
    cfg: &Config,
    pid: i32,
) -> bool {
    pid > 1
        && obs.current_uid != 0
        && proc_info.uid == obs.current_uid
        && basename(&proc_info.name) == DUTY_ALLOWED_NAME
        && duty_cfg_allows_mdworker(cfg)
}

impl TempoController {
    pub fn managed_duty_pids(&self) -> Vec<i32> {
        let mut v: Vec<i32> = self.duty.keys().copied().collect();
        v.sort_unstable();
        v
    }

    pub fn apply(
        &mut self,
        actions: &[Action],
        obs: &Observation,
        cfg: &Config,
        sink: &dyn SignalSink,
    ) -> Vec<String> {
        let mut logs = Vec::new();
        for action in actions {
            match action {
                Action::SetNice { pid, nice } => {
                    if uid_of(obs, *pid) != Some(obs.current_uid) {
                        continue;
                    }
                    if *pid <= 1 || obs.current_uid == 0 {
                        continue;
                    }
                    let orig = obs
                        .processes
                        .iter()
                        .find(|p| p.pid == *pid)
                        .map(|p| p.nice)
                        .unwrap_or(0);
                    match try_set_nice(*pid, *nice) {
                        Ok(()) => {
                            if !self.original_nice.contains_key(pid) {
                                self.original_nice.insert(*pid, orig);
                            }
                            self.effective = true;
                            logs.push(format!("set_nice pid={} nice={}", pid, nice));
                        }
                        Err(err) => {
                            logs.push(format!("set_nice_failed pid={} {}", pid, err));
                        }
                    }
                }
                Action::RestoreNice { pid } => {
                    if let Some(orig) = self.original_nice.get(pid).copied() {
                        match try_set_nice(*pid, orig) {
                            Ok(()) => {
                                self.original_nice.remove(pid);
                                logs.push(format!("restore_nice pid={} nice={}", pid, orig));
                            }
                            Err(err) => {
                                logs.push(format!("restore_nice_failed pid={} {}", pid, err));
                            }
                        }
                    }
                }
                Action::DutyCycle { pid, duty_percent } => {
                    if uid_of(obs, *pid) != Some(obs.current_uid) {
                        continue;
                    }
                    let Some(proc_info) = obs.processes.iter().find(|p| p.pid == *pid) else {
                        continue;
                    };
                    if !duty_target_allowed(proc_info, obs, cfg, *pid) {
                        continue;
                    }
                    self.duty.insert(*pid, *duty_percent);
                    self.effective = true;
                    logs.push(format!("duty_cycle pid={} duty={}%", pid, duty_percent));
                }
                Action::RestoreDuty { pid } => {
                    self.duty.remove(pid);
                    if self.stopped.contains(pid) {
                        let target_uid = self.stopped_uid.get(pid).copied().unwrap_or(0);
                        let allowed = &cfg.background.duty_cycle_names;
                        if !sink.verify(*pid, target_uid, allowed) {
                            self.stopped.remove(pid);
                            self.stopped_uid.remove(pid);
                            logs.push(format!("cont_unverified pid={} dropped", pid));
                        } else {
                            match sink.cont(*pid) {
                                Ok(()) => {
                                    self.stopped.remove(pid);
                                    self.stopped_uid.remove(pid);
                                    logs.push(format!("cont pid={}", pid));
                                }
                                Err(err) => {
                                    logs.push(format!("cont_failed pid={} {}", pid, err));
                                }
                            }
                        }
                    } else {
                        logs.push(format!("restore_duty pid={}", pid));
                    }
                }
            }
        }

        self.phase = self.phase.wrapping_add(1) % 100;

        let mut duty_items: Vec<(i32, u8)> = self.duty.iter().map(|(k, v)| (*k, *v)).collect();
        duty_items.sort_unstable_by_key(|(pid, _)| *pid);

        for (pid, duty_percent) in duty_items {
            if pid <= 1 {
                self.duty.remove(&pid);
                self.stopped.remove(&pid);
                self.stopped_uid.remove(&pid);
                logs.push(format!("skip pid={} (guard)", pid));
                continue;
            }
            if obs.current_uid == 0 {
                continue;
            }
            let running = self.phase < duty_percent;
            if running {
                if self.stopped.contains(&pid) {
                    let target_uid = self.stopped_uid.get(&pid).copied().unwrap_or(0);
                    let allowed = &cfg.background.duty_cycle_names;
                    if !sink.verify(pid, target_uid, allowed) {
                        self.stopped.remove(&pid);
                        self.stopped_uid.remove(&pid);
                        self.duty.remove(&pid);
                        logs.push(format!("cont_unverified pid={} dropped", pid));
                        continue;
                    }
                    match sink.cont(pid) {
                        Ok(()) => {
                            self.stopped.remove(&pid);
                            self.stopped_uid.remove(&pid);
                            logs.push(format!("cont pid={}", pid));
                        }
                        Err(err) => {
                            logs.push(format!("cont_failed pid={} {}", pid, err));
                        }
                    }
                }
            } else if !self.stopped.contains(&pid) {
                let allowed = &cfg.background.duty_cycle_names;
                if !sink.verify(pid, obs.current_uid, allowed) {
                    self.duty.remove(&pid);
                    self.stopped.remove(&pid);
                    self.stopped_uid.remove(&pid);
                    logs.push(format!("unverified pid={} dropped", pid));
                    continue;
                }
                match sink.stop(pid) {
                    Ok(()) => {
                        self.stopped.insert(pid);
                        self.stopped_uid.insert(pid, obs.current_uid);
                        logs.push(format!("stop pid={}", pid));
                    }
                    Err(err) => {
                        logs.push(format!("stop_failed pid={} {}", pid, err));
                    }
                }
            }
        }

        logs
    }

    pub fn restore_all(&mut self, sink: &dyn SignalSink) -> Vec<String> {
        let mut logs = Vec::new();
        let allowed = vec![DUTY_ALLOWED_NAME.to_string()];

        let mut stopped: Vec<i32> = self.stopped.iter().copied().collect();
        stopped.sort_unstable();
        for pid in stopped {
            let target_uid = self.stopped_uid.get(&pid).copied().unwrap_or(0);
            if !sink.verify(pid, target_uid, &allowed) {
                self.stopped.remove(&pid);
                self.stopped_uid.remove(&pid);
                self.duty.remove(&pid);
                logs.push(format!("cont_unverified pid={} dropped", pid));
                continue;
            }
            match sink.cont(pid) {
                Ok(()) => {
                    self.stopped.remove(&pid);
                    self.stopped_uid.remove(&pid);
                    self.duty.remove(&pid);
                    logs.push(format!("cont pid={}", pid));
                }
                Err(err) => {
                    logs.push(format!("cont_failed pid={} {}", pid, err));
                }
            }
        }

        let mut nices: Vec<(i32, i32)> = self.original_nice.iter().map(|(k, v)| (*k, *v)).collect();
        nices.sort_unstable_by_key(|(pid, _)| *pid);
        for (pid, orig) in nices {
            match try_set_nice(pid, orig) {
                Ok(()) => {
                    self.original_nice.remove(&pid);
                    logs.push(format!("restore_nice pid={} nice={}", pid, orig));
                }
                Err(err) => {
                    logs.push(format!("restore_nice_failed pid={} {}", pid, err));
                }
            }
        }
        self.duty.clear();
        logs
    }
}

impl Drop for TempoController {
    fn drop(&mut self) {
        let logs = self.restore_all(&RealSignals);
        for line in logs {
            if line.contains("_failed") || line.contains("unverified") {
                eprintln!("genoz-tempo: {}", line);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use genoz_cortex::{MemorySample, ProcInfo, ThermalLevel};
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct FakeSink {
        events: RefCell<Vec<String>>,
        allow_verify: Cell<bool>,
        deny: RefCell<HashSet<i32>>,
        fail_stop: Cell<bool>,
        fail_cont: Cell<bool>,
    }

    impl FakeSink {
        fn allowing() -> Self {
            FakeSink {
                allow_verify: Cell::new(true),
                ..Default::default()
            }
        }
        fn take(&self) -> Vec<String> {
            self.events.borrow().clone()
        }
        fn deny_pid(&self, pid: i32) {
            self.deny.borrow_mut().insert(pid);
        }
    }

    impl SignalSink for FakeSink {
        fn stop(&self, pid: i32) -> Result<(), String> {
            if self.fail_stop.get() {
                return Err("injected stop failure".into());
            }
            self.events.borrow_mut().push(format!("stop {}", pid));
            Ok(())
        }
        fn cont(&self, pid: i32) -> Result<(), String> {
            if self.fail_cont.get() {
                return Err("injected cont failure".into());
            }
            self.events.borrow_mut().push(format!("cont {}", pid));
            Ok(())
        }
        fn verify(&self, pid: i32, uid: u32, allowed: &[String]) -> bool {
            if !self.allow_verify.get() {
                return false;
            }
            if self.deny.borrow().contains(&pid) {
                return false;
            }
            if uid == 0 || pid <= 1 {
                return false;
            }
            allowed.iter().any(|a| basename(a) == DUTY_ALLOWED_NAME)
        }
    }

    fn proc(pid: i32, uid: u32, name: &str) -> ProcInfo {
        ProcInfo {
            pid,
            ppid: 1,
            uid,
            name: name.to_string(),
            cmdline: format!("/usr/libexec/{}", name),
            rss_bytes: 1024 * 1024,
            cpu_pct: 10.0,
            nice: 0,
        }
    }

    fn obs(uid: u32, procs: Vec<ProcInfo>) -> Observation {
        Observation {
            ts_ms: 1000,
            current_uid: uid,
            processes: procs,
            memory: MemorySample::default(),
            thermal: ThermalLevel::Nominal,
            on_ac: true,
            battery_pct: 100,
        }
    }

    #[test]
    fn duty_50_alternates_stop_and_cont() {
        let cfg = Config::default();
        let mut tempo = TempoController::default();
        tempo.phase = 49;
        let sink = FakeSink::allowing();
        let o = obs(501, vec![proc(4242, 501, "mdworker_shared")]);
        let actions = vec![Action::DutyCycle {
            pid: 4242,
            duty_percent: 50,
        }];
        for _ in 0..400 {
            tempo.apply(&actions, &o, &cfg, &sink);
        }
        let ev = sink.take();
        let stops = ev.iter().filter(|e| *e == "stop 4242").count();
        let conts = ev.iter().filter(|e| *e == "cont 4242").count();
        assert_eq!(stops, 4, "stops={}", stops);
        assert_eq!(conts, 4, "conts={}", conts);
        for w in ev.windows(2) {
            assert_ne!(w[0], w[1], "events did not alternate: {:?}", ev);
        }
    }

    #[test]
    fn other_uid_is_ignored() {
        let cfg = Config::default();
        let mut tempo = TempoController::default();
        tempo.phase = 49;
        let sink = FakeSink::allowing();
        let o = obs(501, vec![proc(4242, 502, "mdworker_shared")]);
        let actions = vec![Action::DutyCycle {
            pid: 4242,
            duty_percent: 50,
        }];
        let logs = tempo.apply(&actions, &o, &cfg, &sink);
        assert!(tempo.managed_duty_pids().is_empty());
        assert!(sink.take().is_empty());
        assert!(logs.is_empty());
    }

    #[test]
    fn config_override_cannot_widen_duty_targets() {
        let mut cfg = Config::default();
        cfg.background.duty_cycle_names = vec!["mds".to_string()];
        let mut tempo = TempoController::default();
        tempo.phase = 49;
        let sink = FakeSink::allowing();
        let o = obs(501, vec![proc(4242, 501, "mds")]);
        let actions = vec![Action::DutyCycle {
            pid: 4242,
            duty_percent: 50,
        }];
        let logs = tempo.apply(&actions, &o, &cfg, &sink);
        assert!(sink.take().is_empty());
        assert!(tempo.managed_duty_pids().is_empty());
        assert!(logs.is_empty());

        // mdworker_shared is also refused when config omits it.
        let mw = obs(501, vec![proc(4343, 501, "mdworker_shared")]);
        let actions = vec![Action::DutyCycle {
            pid: 4343,
            duty_percent: 50,
        }];
        let _ = tempo.apply(&actions, &mw, &cfg, &sink);
        assert!(sink.take().is_empty());
        assert!(tempo.managed_duty_pids().is_empty());
    }

    #[test]
    fn only_mdworker_shared_allowed_with_extra_config_name() {
        let mut cfg = Config::default();
        cfg.background.duty_cycle_names =
            vec!["mdworker_shared".to_string(), "mds".to_string()];
        let mut tempo = TempoController::default();
        tempo.phase = 49;
        let sink = FakeSink::allowing();
        let o = obs(
            501,
            vec![
                proc(4242, 501, "mds"),
                proc(4343, 501, "mdworker_shared"),
            ],
        );
        let actions = vec![
            Action::DutyCycle {
                pid: 4242,
                duty_percent: 50,
            },
            Action::DutyCycle {
                pid: 4343,
                duty_percent: 50,
            },
        ];
        tempo.apply(&actions, &o, &cfg, &sink);
        let ev = sink.take();
        assert!(!ev.contains(&"stop 4242".to_string()), "mds was stopped");
        assert!(ev.contains(&"stop 4343".to_string()));
        assert_eq!(tempo.managed_duty_pids(), vec![4343]);
    }

    #[test]
    fn restore_all_conts_every_stopped_pid() {
        let cfg = Config::default();
        let mut tempo = TempoController::default();
        tempo.phase = 49;
        let sink = FakeSink::allowing();
        let o = obs(
            501,
            vec![
                proc(4242, 501, "mdworker_shared"),
                proc(4343, 501, "mdworker_shared"),
            ],
        );
        let actions = vec![
            Action::DutyCycle {
                pid: 4242,
                duty_percent: 50,
            },
            Action::DutyCycle {
                pid: 4343,
                duty_percent: 50,
            },
        ];
        tempo.apply(&actions, &o, &cfg, &sink);
        assert!(tempo.stopped.contains(&4242));
        assert!(tempo.stopped.contains(&4343));
        let logs = tempo.restore_all(&sink);
        assert!(logs.iter().any(|l| l == "cont pid=4242"));
        assert!(logs.iter().any(|l| l == "cont pid=4343"));
        let ev = sink.take();
        assert!(ev.contains(&"stop 4242".to_string()));
        assert!(ev.contains(&"stop 4343".to_string()));
        assert!(ev.contains(&"cont 4242".to_string()));
        assert!(ev.contains(&"cont 4343".to_string()));
        assert!(tempo.stopped.is_empty());
        assert!(tempo.managed_duty_pids().is_empty());
    }

    #[test]
    fn pid_reuse_on_running_tick_is_not_sent_cont() {
        let cfg = Config::default();
        let mut tempo = TempoController::default();
        tempo.phase = 49;
        let sink = FakeSink::allowing();
        let o = obs(501, vec![proc(100, 501, "mdworker_shared")]);
        let actions = vec![Action::DutyCycle {
            pid: 100,
            duty_percent: 50,
        }];
        tempo.apply(&actions, &o, &cfg, &sink);
        assert!(tempo.stopped.contains(&100));
        sink.deny_pid(100);
        tempo.phase = 99;
        let logs = tempo.apply(&actions, &o, &cfg, &sink);
        let ev = sink.take();
        assert!(!ev.contains(&"cont 100".to_string()), "cont sent on reuse");
        assert!(logs.iter().any(|l| l.contains("cont_unverified pid=100")));
        assert!(!tempo.stopped.contains(&100));
        assert!(tempo.managed_duty_pids().is_empty());
    }

    #[test]
    fn pid_reuse_on_restore_all_is_not_sent_cont() {
        let cfg = Config::default();
        let mut tempo = TempoController::default();
        tempo.phase = 49;
        let sink = FakeSink::allowing();
        let o = obs(501, vec![proc(100, 501, "mdworker_shared")]);
        let actions = vec![Action::DutyCycle {
            pid: 100,
            duty_percent: 50,
        }];
        tempo.apply(&actions, &o, &cfg, &sink);
        sink.deny_pid(100);
        let logs = tempo.restore_all(&sink);
        let ev = sink.take();
        assert!(!ev.contains(&"cont 100".to_string()));
        assert!(logs.iter().any(|l| l.contains("cont_unverified pid=100")));
        assert!(tempo.stopped.is_empty());
        assert!(tempo.duty.is_empty());
    }

    #[test]
    fn failed_stop_keeps_pid_out_of_stopped_and_restore_does_not_cont() {
        let cfg = Config::default();
        let mut tempo = TempoController::default();
        tempo.phase = 49;
        let sink = FakeSink::allowing();
        sink.fail_stop.set(true);
        let o = obs(501, vec![proc(100, 501, "mdworker_shared")]);
        let actions = vec![Action::DutyCycle {
            pid: 100,
            duty_percent: 50,
        }];
        let logs = tempo.apply(&actions, &o, &cfg, &sink);
        assert!(logs.iter().any(|l| l.contains("stop_failed pid=100")));
        assert!(!tempo.stopped.contains(&100));
        let ev = sink.take();
        assert!(!ev.contains(&"stop 100".to_string()));
        let logs = tempo.restore_all(&sink);
        assert!(!logs.iter().any(|l| l.starts_with("cont pid=")));
        assert!(!sink.take().contains(&"cont 100".to_string()));
    }

    #[test]
    fn failed_cont_is_reported_as_failure_not_success() {
        let cfg = Config::default();
        let mut tempo = TempoController::default();
        tempo.phase = 49;
        let sink = FakeSink::allowing();
        let o = obs(501, vec![proc(100, 501, "mdworker_shared")]);
        let actions = vec![Action::DutyCycle {
            pid: 100,
            duty_percent: 50,
        }];
        tempo.apply(&actions, &o, &cfg, &sink);
        assert!(tempo.stopped.contains(&100));
        sink.fail_cont.set(true);
        let logs = tempo.restore_all(&sink);
        assert!(logs.iter().any(|l| l.contains("cont_failed pid=100")), "{:?}", logs);
        assert!(!logs.iter().any(|l| l == "cont pid=100"), "{:?}", logs);
        assert!(tempo.stopped.contains(&100));
        sink.fail_cont.set(false);
    }

    #[test]
    fn set_nice_failure_logged_and_not_restored_as_success() {
        let cfg = Config::default();
        let mut tempo = TempoController::default();
        let sink = FakeSink::allowing();
        let pid = 2_000_000_000;
        let o = obs(501, vec![proc(pid, 501, "some_app")]);
        let actions = vec![Action::SetNice { pid, nice: 10 }];
        let logs = tempo.apply(&actions, &o, &cfg, &sink);
        assert!(logs.iter().any(|l| l.contains("set_nice_failed")), "{:?}", logs);
        assert!(tempo.original_nice.is_empty());
        let logs = tempo.restore_all(&sink);
        assert!(!logs.iter().any(|l| l.contains("restore_nice pid=some")));
        assert!(!logs.iter().any(|l| l.starts_with("restore_nice pid=")));
    }

    #[test]
    fn try_set_nice_succeeds_on_child_process() {
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("2")
            .spawn()
            .expect("spawn sleep");
        let pid = child.id() as i32;
        let res = try_set_nice(pid, 10);
        if let Err(e) = res {
            let _ = child.kill();
            let _ = child.wait();
            panic!("try_set_nice failed: {}", e);
        }
        let out = std::process::Command::new("ps")
            .args(["-o", "nice=", "-p", &pid.to_string()])
            .output()
            .expect("ps");
        let nice_val = String::from_utf8_lossy(&out.stdout).trim().parse::<i32>().ok();
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(nice_val, Some(10));
    }

    #[test]
    fn unverified_process_is_dropped_without_signal() {
        let cfg = Config::default();
        let mut tempo = TempoController::default();
        tempo.phase = 49;
        let sink = FakeSink::default();
        let o = obs(501, vec![proc(4242, 501, "mdworker_shared")]);
        let actions = vec![Action::DutyCycle {
            pid: 4242,
            duty_percent: 50,
        }];
        tempo.apply(&actions, &o, &cfg, &sink);
        assert!(sink.take().is_empty());
        assert!(tempo.managed_duty_pids().is_empty());
    }

    #[test]
    fn literal_name_required_even_if_verify_allowlisted() {
        // Real verify must require mdworker_shared regardless of the allowed list.
        // Using a known user-space process (self is not allowed name).
        let pid = std::process::id() as i32;
        let uid = unsafe { libc::getuid() };
        let allowed = vec!["sleep".to_string()];
        assert!(!verify_user_process(pid, uid, &allowed));
        let allowed = vec![DUTY_ALLOWED_NAME.to_string()];
        assert!(!verify_user_process(pid, uid, &allowed));
    }
}
