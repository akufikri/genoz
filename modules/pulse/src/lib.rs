use genoz_cortex::{MemorySample, Observation, ProcInfo, ThermalLevel};
use std::ffi::c_void;
use std::time::{SystemTime, UNIX_EPOCH};

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const i8) -> *mut c_void;
    fn sel_registerName(name: *const i8) -> *mut c_void;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

fn split_first_n(line: &str, n: usize) -> Option<(Vec<&str>, &str)> {
    let mut rest = line.trim();
    let mut fields = Vec::with_capacity(n);
    for _ in 0..n {
        rest = rest.trim_start();
        if rest.is_empty() {
            return None;
        }
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        fields.push(&rest[..end]);
        rest = &rest[end..];
    }
    Some((fields, rest.trim()))
}

pub fn parse_ps(output: &str) -> Vec<ProcInfo> {
    let mut out = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((f, cmd)) = split_first_n(line, 6) else {
            continue;
        };
        let (Ok(pid), Ok(ppid), Ok(uid), Ok(cpu), Ok(rss_kb), Ok(nice)) = (
            f[0].parse::<i32>(),
            f[1].parse::<i32>(),
            f[2].parse::<u32>(),
            f[3].parse::<f32>(),
            f[4].parse::<u64>(),
            f[5].parse::<i32>(),
        ) else {
            continue;
        };
        let cmd = cmd.trim();
        let first = cmd.split_whitespace().next().unwrap_or("");
        let name = first.rsplit('/').next().unwrap_or(first).to_string();
        out.push(ProcInfo {
            pid,
            ppid,
            uid,
            name,
            cmdline: cmd.to_string(),
            rss_bytes: rss_kb.saturating_mul(1024),
            cpu_pct: cpu,
            nice,
        });
    }
    out
}

fn value_after_colon(line: &str) -> Option<u64> {
    let (_, v) = line.split_once(':')?;
    let digits: String = v
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == ',')
        .filter(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

fn find_metric(output: &str, key: &str) -> Option<u64> {
    output
        .lines()
        .find(|l| l.trim_start().starts_with(key))
        .and_then(value_after_colon)
}

pub fn parse_vm_stat(output: &str) -> MemorySample {
    MemorySample {
        free_pct: 0.0,
        compressor_pages: find_metric(output, "Pages occupied by compressor").unwrap_or(0),
        swap_used_mb: 0.0,
        swapins: 0,
        swapouts: 0,
        pageins: find_metric(output, "Pageins").unwrap_or(0),
        pageouts: find_metric(output, "Pageouts").unwrap_or(0),
        compressions: find_metric(output, "Compressions").unwrap_or(0),
        decompressions: find_metric(output, "Decompressions").unwrap_or(0),
    }
}

fn parse_named_u64(output: &str, key: &str) -> u64 {
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(key) {
            let digits: String = rest
                .trim_start_matches(':')
                .trim_start()
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if let Ok(v) = digits.parse::<u64>() {
                return v;
            }
        }
    }
    0
}

pub fn parse_memory_pressure(output: &str) -> (u64, u64) {
    (
        parse_named_u64(output, "Swapins"),
        parse_named_u64(output, "Swapouts"),
    )
}

pub fn map_thermal(raw: i64) -> ThermalLevel {
    match raw {
        1 => ThermalLevel::Fair,
        2 => ThermalLevel::Serious,
        3 => ThermalLevel::Critical,
        _ => ThermalLevel::Nominal,
    }
}

pub fn read_thermal_raw() -> i64 {
    unsafe {
        let pool = objc_autoreleasePoolPush();
        let cls_name = b"NSProcessInfo\0";
        let sel_proc = b"processInfo\0";
        let sel_therm = b"thermalState\0";
        let cls = objc_getClass(cls_name.as_ptr() as *const i8);
        if cls.is_null() {
            objc_autoreleasePoolPop(pool);
            return 0;
        }
        let s_proc = sel_registerName(sel_proc.as_ptr() as *const i8);
        let s_therm = sel_registerName(sel_therm.as_ptr() as *const i8);
        let f_info: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let info = f_info(cls, s_proc);
        if info.is_null() {
            objc_autoreleasePoolPop(pool);
            return 0;
        }
        let f_state: extern "C" fn(*mut c_void, *mut c_void) -> i64 =
            std::mem::transmute(objc_msgSend as *const ());
        let raw = f_state(info, s_therm);
        objc_autoreleasePoolPop(pool);
        raw
    }
}

pub fn read_thermal_level() -> ThermalLevel {
    map_thermal(read_thermal_raw())
}

pub fn read_power() -> (bool, u8) {
    let Ok(out) = std::process::Command::new("pmset")
        .args(["-g", "batt"])
        .output()
    else {
        return (false, 0);
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let on_ac = text.contains("AC Power");
    let mut battery_pct = 0u8;
    for line in text.lines() {
        if line.contains("InternalBattery") {
            if let Some(pct_idx) = line.find('%') {
                let before = &line[..pct_idx];
                let digits: String = before
                    .chars()
                    .rev()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect();
                if let Ok(v) = digits.parse::<u8>() {
                    battery_pct = v;
                }
            }
            break;
        }
    }
    (on_ac, battery_pct)
}

pub fn current_uid() -> u32 {
    unsafe { libc::getuid() }
}

fn parse_swap_used_mb(output: &str) -> f64 {
    let Some(idx) = output.find("used = ") else {
        return 0.0;
    };
    let rest = &output[idx + "used = ".len()..];
    let mut s = String::new();
    for c in rest.chars() {
        if c.is_ascii_digit() || c == '.' {
            s.push(c);
        } else {
            break;
        }
    }
    s.parse::<f64>().unwrap_or(0.0)
}

fn run_output(program: &str, args: &[&str]) -> Result<String, String> {
    let out = std::process::Command::new(program)
        .args(args)
        .output()
        .map_err(|e| format!("failed to run {}: {}", program, e))?;
    if !out.status.success() {
        return Err(format!("{} exited with {:?}", program, out.status.code()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

pub fn sample() -> Result<Observation, String> {
    let vm_stat = run_output("vm_stat", &[])?;
    let ps_output = run_output(
        "ps",
        &["-Ao", "pid=,ppid=,uid=,%cpu=,rss=,nice=,command="],
    )?;

    let mut memory = parse_vm_stat(&vm_stat);

    if let Ok(mp) = run_output("memory_pressure", &[]) {
        let (swapins, swapouts) = parse_memory_pressure(&mp);
        memory.swapins = swapins;
        memory.swapouts = swapouts;
    }

    if let Ok(swap) = run_output("sysctl", &["-n", "vm.swapusage"]) {
        memory.swap_used_mb = parse_swap_used_mb(&swap);
    }

    if let Ok(level) = run_output("sysctl", &["-n", "kern.memorystatus_level"]) {
        memory.free_pct = level.trim().parse::<f32>().unwrap_or(0.0);
    }

    let (on_ac, battery_pct) = read_power();
    let ts_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);

    Ok(Observation {
        ts_ms,
        current_uid: current_uid(),
        processes: parse_ps(&ps_output),
        memory,
        thermal: read_thermal_level(),
        on_ac,
        battery_pct,
    })
}
