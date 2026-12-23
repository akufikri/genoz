use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ServiceResult {
    pub name: String,
    pub success: bool,
    pub message: String,
}

pub fn stop_success(exit_ok: bool, combined: &str) -> bool {
    if exit_ok {
        return true;
    }
    let lower = combined.to_lowercase();
    lower.contains("already stopped")
        || lower.contains("not started")
        || lower.contains("no such file")
        || lower.contains("none")
        || lower.contains("no available formula")
        || lower.contains("not installed")
}

pub fn stop(names: &[String]) -> Vec<ServiceResult> {
    let mut out = Vec::new();
    for name in names {
        let result = std::process::Command::new("brew")
            .args(["services", "stop", name])
            .output();
        match result {
            Ok(o) => {
                let mut msg = String::from_utf8_lossy(&o.stdout).trim().to_string();
                let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                if !err.is_empty() {
                    if !msg.is_empty() {
                        msg.push_str("; ");
                    }
                    msg.push_str(&err);
                }
                let success = stop_success(o.status.success(), &msg);
                out.push(ServiceResult {
                    name: name.clone(),
                    success,
                    message: msg,
                });
            }
            Err(e) => out.push(ServiceResult {
                name: name.clone(),
                success: false,
                message: format!("failed to run brew: {}", e),
            }),
        }
    }
    out
}

pub fn parse_services_list(output: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let cols: Vec<&str> = trimmed.split_whitespace().collect();
        if cols.len() < 2 {
            continue;
        }
        if cols[0] == "Name" {
            continue;
        }
        out.push((cols[0].to_string(), cols[1].to_string()));
    }
    out
}

pub fn parse_statuses(output: &str, names: &[String]) -> Vec<(String, bool)> {
    let parsed = parse_services_list(output);
    names
        .iter()
        .map(|name| {
            let started = parsed
                .iter()
                .any(|(n, status)| n == name && status == "started");
            (name.clone(), started)
        })
        .collect()
}

pub fn status(names: &[String]) -> Vec<(String, bool)> {
    match std::process::Command::new("brew")
        .args(["services", "list"])
        .output()
    {
        Ok(o) => {
            let text = String::from_utf8_lossy(&o.stdout).to_string();
            parse_statuses(&text, names)
        }
        Err(_) => names.iter().map(|n| (n.clone(), false)).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = "\
Name              Status User File
autoupdate        none
emacs             none
mariadb           none
postgresql@15     started d8157 ~/Library/LaunchAgents/homebrew.mxcl.postgresql@15.plist
redis             none
";

    #[test]
    fn parses_services_list() {
        let rows = parse_services_list(FIXTURE);
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0], ("autoupdate".to_string(), "none".to_string()));
        assert_eq!(
            rows[3],
            ("postgresql@15".to_string(), "started".to_string())
        );
        assert_eq!(rows[4], ("redis".to_string(), "none".to_string()));
    }

    #[test]
    fn parses_statuses_for_requested_names() {
        let names = vec![
            "mariadb".to_string(),
            "postgresql@15".to_string(),
            "redis".to_string(),
            "missing".to_string(),
        ];
        let statuses = parse_statuses(FIXTURE, &names);
        assert_eq!(
            statuses,
            vec![
                ("mariadb".to_string(), false),
                ("postgresql@15".to_string(), true),
                ("redis".to_string(), false),
                ("missing".to_string(), false),
            ]
        );
    }

    #[test]
    fn stop_success_is_idempotent() {
        assert!(stop_success(true, "Stopping `mariadb`... (might take a while)"));
        assert!(stop_success(false, "Error: service already stopped"));
        assert!(stop_success(false, "Service not started"));
        assert!(!stop_success(false, "Error: permission denied"));
    }
}
