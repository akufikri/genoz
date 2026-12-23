use std::os::unix::process::CommandExt;
use std::process::Command;

extern "C" {
    fn setiopolicy_np(iotype: i32, scope: i32, policy: i32) -> i32;
}

const IOPOL_TYPE_DISK: i32 = 0;
const IOPOL_SCOPE_PROCESS: i32 = 0;
const IOPOL_THROTTLE: i32 = 3;

pub fn apply_child_policy(nice: i32) {
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, nice);
        let _ = setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_PROCESS, IOPOL_THROTTLE);
    }
}

pub fn run_with_policy(nice: i32, program: &str, args: &[String]) -> i32 {
    let mut cmd = if program.contains('/') {
        Command::new(program)
    } else {
        Command::new(program)
    };
    cmd.args(args);
    unsafe {
        cmd.pre_exec(move || {
            apply_child_policy(nice);
            Ok(())
        });
    }
    match cmd.spawn() {
        Ok(mut child) => match child.wait() {
            Ok(status) => status.code().unwrap_or(1),
            Err(e) => {
                eprintln!("genoz: wait failed: {}", e);
                1
            }
        },
        Err(e) => {
            eprintln!("genoz: spawn {} failed: {}", program, e);
            127
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn true_returns_zero() {
        assert_eq!(run_with_policy(10, "/usr/bin/true", &[]), 0);
    }

    #[test]
    fn false_returns_one() {
        assert_eq!(run_with_policy(10, "/usr/bin/false", &[]), 1);
    }
}
