use clap::{Parser, Subcommand, ValueEnum};
use genoz_cortex::{Config, Observation, ThermalLevel};
use genoz_ember::ThermalGuard;
use genoz_flow as flow;
use genoz_lens as lens;
use genoz_mist as mist;
use genoz_pulse as pulse;
use genoz_quench as quench;
use genoz_tempo::{RealSignals, TempoController};
use genoz_veil as veil;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Parser, Debug)]
#[command(name = "genoz", version, about = "Gentle background CPU/thermal governor for macOS")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    Daemon(DaemonArgs),
    Doctor,
    Lens(LensArgs),
    Quench,
    #[command(name = "run-cmd")]
    RunCmd(RunCmdArgs),
}

#[derive(clap::Args, Debug)]
struct DaemonArgs {
    #[arg(long)]
    config: Option<PathBuf>,
    #[arg(long)]
    poll_ms: Option<u64>,
    #[arg(long)]
    dry_run: bool,
    #[arg(long)]
    once: bool,
    #[arg(long, value_enum)]
    simulate_thermal: Option<SimThermal>,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum SimThermal {
    Nominal,
    Fair,
    Serious,
    Critical,
}

impl SimThermal {
    fn into_level(self) -> ThermalLevel {
        match self {
            SimThermal::Nominal => ThermalLevel::Nominal,
            SimThermal::Fair => ThermalLevel::Fair,
            SimThermal::Serious => ThermalLevel::Serious,
            SimThermal::Critical => ThermalLevel::Critical,
        }
    }
}

#[derive(clap::Args, Debug)]
struct LensArgs {
    #[arg(long, default_value_t = 10)]
    seconds: u64,
    #[arg(long)]
    json: bool,
}

#[derive(clap::Args, Debug)]
struct RunCmdArgs {
    #[arg(trailing_var_arg = true, allow_hyphen_values = true, required = true)]
    argv: Vec<String>,
}

fn default_config_path() -> PathBuf {
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() => PathBuf::from(home)
            .join(".config")
            .join("genoz")
            .join("config.toml"),
        _ => PathBuf::from("/tmp/genoz-config.toml"),
    }
}

fn load_or_init(path: &Path) -> Result<Config, String> {
    if !path.exists() {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create {}: {}", parent.display(), e))?;
        }
        let default_text = toml::to_string_pretty(&Config::default())
            .map_err(|e| format!("failed to serialize default config: {}", e))?;
        std::fs::write(path, default_text)
            .map_err(|e| format!("failed to write {}: {}", path.display(), e))?;
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("failed to read {}: {}", path.display(), e))?;
    toml::from_str::<Config>(&text)
        .map_err(|e| format!("failed to parse {}: {}", path.display(), e))
}

fn command_output(program: &str, args: &[&str]) -> Option<(bool, String)> {
    std::process::Command::new(program)
        .args(args)
        .output()
        .ok()
        .map(|o| {
            let mut text = String::from_utf8_lossy(&o.stdout).to_string();
            let err = String::from_utf8_lossy(&o.stderr).to_string();
            if !err.trim().is_empty() {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(&err);
            }
            (o.status.success(), text)
        })
}

fn run_cycle(
    obs: Option<Observation>,
    simulate: Option<SimThermal>,
    cfg: &Config,
    tempo: &mut TempoController,
    guard: &mut ThermalGuard,
    dry_run: bool,
) -> Option<(Observation, Vec<genoz_cortex::Action>, ThermalLevel, genoz_cortex::MemoryLevel)> {
    let mut obs = match obs {
        Some(o) => o,
        None => match pulse::sample() {
            Ok(o) => o,
            Err(e) => {
                eprintln!("genoz: sample failed: {}", e);
                return None;
            }
        },
    };
    if let Some(sim) = simulate {
        obs.thermal = sim.into_level();
    }
    let eff = guard.update(obs.thermal, obs.ts_ms, cfg.thermal.exit_hysteresis_s);
    let mem_level = mist::level(&obs.memory, &cfg.memory);
    let mut actions = genoz_cortex::decide_with_managed(
        &obs,
        cfg,
        eff,
        mem_level,
        &tempo.managed_duty_pids(),
    );
    actions.extend(veil::decide_renderer_actions(&obs, cfg, eff));
    if !dry_run {
        tempo.apply(&actions, &obs, cfg, &RealSignals);
    }
    Some((obs, actions, eff, mem_level))
}

pub fn root_refusal(uid: u32) -> Option<&'static str> {
    if uid == 0 {
        Some("genoz: run as login user, not root")
    } else {
        None
    }
}

fn cmd_daemon(args: DaemonArgs) -> i32 {
    if let Some(msg) = root_refusal(unsafe { libc::getuid() }) {
        eprintln!("{}", msg);
        return 2;
    }
    let path = args
        .config
        .clone()
        .unwrap_or_else(default_config_path);
    let mut cfg = match load_or_init(&path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("genoz: {}", e);
            return 1;
        }
    };
    if let Some(ms) = args.poll_ms {
        cfg.general.poll_ms = ms;
    }

    let mut tempo = TempoController::default();
    let mut guard = ThermalGuard::default();

    if args.once {
        let Some((obs, actions, eff, mem_level)) =
            run_cycle(None, args.simulate_thermal, &cfg, &mut tempo, &mut guard, args.dry_run)
        else {
            return 1;
        };
        let out = serde_json::json!({
            "observation": obs,
            "actions": actions,
            "dry_run": args.dry_run,
        });
        match serde_json::to_string_pretty(&out) {
            Ok(s) => println!("{}", s),
            Err(e) => {
                eprintln!("genoz: serialize failed: {}", e);
                tempo.restore_all(&RealSignals);
                return 1;
            }
        }
        if !args.dry_run {
            tempo.restore_all(&RealSignals);
        }
        let _ = (eff, mem_level);
        return 0;
    }

    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = stop.clone();
    if let Err(e) = ctrlc::set_handler(move || {
        stop_flag.store(true, Ordering::SeqCst);
    }) {
        eprintln!("genoz: failed to install signal handler: {}", e);
    }

    let mut prev_sig: Option<String> = None;
    let poll_ms = cfg.general.poll_ms.max(1);
    while !stop.load(Ordering::SeqCst) {
        if let Some((_obs, actions, eff, mem_level)) = run_cycle(
            None,
            args.simulate_thermal,
            &cfg,
            &mut tempo,
            &mut guard,
            args.dry_run,
        ) {
            let sig = format!("{:?}", actions);
            if prev_sig.as_deref() != Some(sig.as_str()) {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0);
                let summary = genoz_cortex::action_summary(&actions);
                eprintln!(
                    "ts={} thermal={:?} mem={:?} actions={} summary={:?}",
                    now,
                    eff,
                    mem_level,
                    actions.len(),
                    summary
                );
                prev_sig = Some(sig);
            }
        }
        std::thread::sleep(Duration::from_millis(poll_ms));
    }
    tempo.restore_all(&RealSignals);
    0
}

fn cmd_doctor() -> i32 {
    let mut failed = false;
    let mut check = |ok: bool, label: String| {
        if ok {
            println!("PASS {}", label);
        } else {
            println!("FAIL {}", label);
            failed = true;
        }
        ok
    };

    let arch_ok = std::env::consts::OS == "macos" && std::env::consts::ARCH == "aarch64";
    check(
        arch_ok,
        format!("platform {} {}", std::env::consts::OS, std::env::consts::ARCH),
    );

    let uid = unsafe { libc::getuid() };
    check(uid != 0, format!("uid {} non-root", uid));

    let ps_ok = command_output("ps", &["-Ao", "pid="])
        .map(|(ok, _)| ok)
        .unwrap_or(false);
    check(ps_ok, "ps -Ao pid=".to_string());

    let mem_ok = command_output("sysctl", &["-n", "kern.memorystatus_level"])
        .map(|(ok, text)| ok && text.trim().parse::<i64>().is_ok())
        .unwrap_or(false);
    check(mem_ok, "sysctl kern.memorystatus_level".to_string());

    let vm_ok = command_output("vm_stat", &[])
        .map(|(ok, text)| ok && !text.trim().is_empty())
        .unwrap_or(false);
    check(vm_ok, "vm_stat".to_string());

    let mp_ok = command_output("memory_pressure", &[])
        .map(|(ok, text)| ok || !text.trim().is_empty())
        .unwrap_or(false);
    check(mp_ok, "memory_pressure".to_string());

    let brew_ok = command_output("brew", &["--version"])
        .map(|(ok, text)| ok && !text.trim().is_empty())
        .unwrap_or(false);
    check(brew_ok, "brew --version".to_string());

    let raw = pulse::read_thermal_raw();
    let level = pulse::read_thermal_level();
    check(
        (0..=3).contains(&raw),
        format!("thermal level {} ({:?})", raw, level),
    );

    let path = default_config_path();
    let cfg = match load_or_init(&path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("genoz: {}", e);
            return 1;
        }
    };
    for (name, started) in quench::status(&cfg.services.stop) {
        println!(
            "SERVICE {} {}",
            name,
            if started { "started" } else { "not-started" }
        );
    }

    if failed {
        1
    } else {
        0
    }
}

fn cmd_lens(args: LensArgs) -> i32 {
    let report = lens::audit(args.seconds);
    if args.json {
        match serde_json::to_string_pretty(&report) {
            Ok(s) => println!("{}", s),
            Err(e) => {
                eprintln!("genoz: serialize failed: {}", e);
                return 1;
            }
        }
    } else {
        println!(
            "samples={} seconds={} edge_procs={} total_rss_mb={:.1} avg_cpu_pct={:.1}",
            report.samples,
            report.seconds,
            report.total_procs,
            report.total_rss_mb,
            report.avg_cpu_pct
        );
        for (kind, g) in &report.groups {
            println!(
                "  {:<10} count={:<3} rss_mb={:.1} cpu_pct={:.1}",
                kind, g.count, g.rss_mb, g.cpu_pct
            );
        }
        for t in &report.top {
            println!(
                "  pid={:<7} {:<9} rss_mb={:.1} cpu={:.1} {}",
                t.pid, t.kind, t.rss_mb, t.cpu_pct, t.cmdline
            );
        }
    }
    0
}

fn cmd_quench() -> i32 {
    let path = default_config_path();
    let cfg = match load_or_init(&path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("genoz: {}", e);
            return 1;
        }
    };
    for r in quench::stop(&cfg.services.stop) {
        println!(
            "{} {} {}",
            if r.success { "OK" } else { "FAIL" },
            r.name,
            r.message
        );
    }
    let statuses = quench::status(&cfg.services.stop);
    for (name, started) in &statuses {
        println!(
            "{} {}",
            name,
            if *started { "started" } else { "not-started" }
        );
    }
    if statuses.iter().any(|(_, started)| *started) {
        1
    } else {
        0
    }
}

fn cmd_run_cmd(args: RunCmdArgs) -> i32 {
    if args.argv.is_empty() {
        eprintln!("genoz: run-cmd requires a program");
        return 2;
    }
    let path = default_config_path();
    let cfg = match load_or_init(&path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("genoz: {}", e);
            return 1;
        }
    };
    let program = &args.argv[0];
    let rest = &args.argv[1..];
    flow::run_with_policy(cfg.wrapper.nice, program, rest)
}

fn main() {
    let cli = Cli::parse();
    let code = match cli.command {
        Commands::Daemon(args) => cmd_daemon(args),
        Commands::Doctor => cmd_doctor(),
        Commands::Lens(args) => cmd_lens(args),
        Commands::Quench => cmd_quench(),
        Commands::RunCmd(args) => cmd_run_cmd(args),
    };
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_daemon_flags() {
        let cli = Cli::try_parse_from([
            "genoz",
            "daemon",
            "--config",
            "/tmp/x.toml",
            "--poll-ms",
            "250",
            "--dry-run",
            "--once",
            "--simulate-thermal",
            "serious",
        ])
        .unwrap();
        match cli.command {
            Commands::Daemon(a) => {
                assert_eq!(a.config, Some(PathBuf::from("/tmp/x.toml")));
                assert_eq!(a.poll_ms, Some(250));
                assert!(a.dry_run);
                assert!(a.once);
                assert!(matches!(a.simulate_thermal, Some(SimThermal::Serious)));
            }
            _ => panic!("wrong subcommand"),
        }
    }

    #[test]
    fn rejects_bad_simulate_thermal() {
        let err = Cli::try_parse_from([
            "genoz",
            "daemon",
            "--simulate-thermal",
            "boiling",
        ]);
        assert!(err.is_err());
    }

    #[test]
    fn lens_defaults_to_ten_seconds() {
        let cli = Cli::try_parse_from(["genoz", "lens"]).unwrap();
        match cli.command {
            Commands::Lens(a) => {
                assert_eq!(a.seconds, 10);
                assert!(!a.json);
            }
            _ => panic!("wrong subcommand"),
        }
        let cli = Cli::try_parse_from(["genoz", "lens", "--seconds", "2", "--json"]).unwrap();
        match cli.command {
            Commands::Lens(a) => {
                assert_eq!(a.seconds, 2);
                assert!(a.json);
            }
            _ => panic!("wrong subcommand"),
        }
    }

    #[test]
    fn parses_run_cmd_with_double_dash() {
        let cli = Cli::try_parse_from([
            "genoz",
            "run-cmd",
            "--",
            "/bin/sh",
            "-c",
            "ps -o nice= -p $$",
        ])
        .unwrap();
        match cli.command {
            Commands::RunCmd(a) => {
                assert_eq!(a.argv, vec!["/bin/sh", "-c", "ps -o nice= -p $$"]);
            }
            _ => panic!("wrong subcommand"),
        }
    }

    #[test]
    fn root_refusal_returns_exit_two_message() {
        assert_eq!(
            root_refusal(0),
            Some("genoz: run as login user, not root")
        );
        assert_eq!(root_refusal(501), None);
        assert_eq!(root_refusal(1000), None);
    }

    #[test]
    fn parses_quench_and_doctor() {
        assert!(matches!(
            Cli::try_parse_from(["genoz", "quench"]).unwrap().command,
            Commands::Quench
        ));
        assert!(matches!(
            Cli::try_parse_from(["genoz", "doctor"]).unwrap().command,
            Commands::Doctor
        ));
    }
}
