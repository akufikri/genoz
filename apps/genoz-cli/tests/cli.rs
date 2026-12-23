use serde_json::Value;
use std::process::Command;

fn genoz() -> Command {
    Command::new(env!("CARGO_BIN_EXE_genoz"))
}

fn temp_config(tag: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!(
        "genoz-cli-test-{}-{}.toml",
        tag,
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    path
}

#[test]
fn once_dry_run_emits_valid_json_and_user_only_actions() {
    let cfg = temp_config("once");
    let out = genoz()
        .args(["daemon", "--once", "--dry-run", "--config"])
        .arg(&cfg)
        .output()
        .expect("spawn genoz");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).expect("valid json");
    assert_eq!(v["dry_run"], Value::Bool(true));
    let actions = v["actions"].as_array().expect("actions array");
    let procs = v["observation"]["processes"]
        .as_array()
        .expect("processes array");
    assert!(!procs.is_empty(), "observation.processes must be non-empty");
    let uid = v["observation"]["current_uid"].as_u64().unwrap();
    assert_ne!(uid, 0);

    for pid_val in procs.iter().filter_map(|p| p["pid"].as_i64()) {
        let _ = pid_val;
    }
    let mut pid_uid = std::collections::HashMap::new();
    for p in procs {
        let pid = p["pid"].as_i64().unwrap() as i32;
        let puid = p["uid"].as_u64().unwrap();
        pid_uid.insert(pid, puid);
    }
    for a in actions {
        let pid = a["pid"].as_i64().unwrap() as i32;
        assert!(pid > 1, "action pid must not be init/root: {}", pid);
        let puid = pid_uid.get(&pid).copied().expect("action pid in observation");
        assert_eq!(puid, uid, "action pid {} must belong to current uid", pid);
    }
    let _ = std::fs::remove_file(&cfg);
}

#[test]
fn simulate_thermal_serious_duty_capped() {
    let mut cmd = genoz();
    cmd.args([
        "daemon",
        "--once",
        "--dry-run",
        "--simulate-thermal",
        "serious",
        "--config",
    ]);
    let cfg = temp_config("thermal");
    let out = cmd.arg(&cfg).output().expect("spawn genoz");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).expect("valid json");
    assert_eq!(v["dry_run"], Value::Bool(true));
    let actions = v["actions"].as_array().expect("actions array");
    let procs = v["observation"]["processes"].as_array().unwrap();
    let uid = v["observation"]["current_uid"].as_u64().unwrap();
    let has_mdworker = procs.iter().any(|p| {
        p["uid"].as_u64() == Some(uid)
            && p["name"].as_str() == Some("mdworker_shared")
            && p["uid"].as_u64() != Some(0)
    });
    if has_mdworker {
        for a in actions {
            if a["action"].as_str() == Some("duty_cycle") {
                let duty = a["duty_percent"].as_u64().unwrap();
                assert!(duty <= 33, "duty {} should be capped under serious thermal", duty);
            }
        }
    }
    let _ = std::fs::remove_file(&cfg);
}
