use genoz_cortex::ThermalLevel;
use genoz_pulse::{
    current_uid, map_thermal, parse_memory_pressure, parse_ps, parse_vm_stat,
};

#[test]
fn parse_ps_handles_paths_and_args() {
    let fixture = "\
  123     1   501   2.5  20480   0 /usr/libexec/mdworker_shared -s mdworker -c MDSImporterWorker
  456   100   501  12.0 512000  10 /Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge --type=renderer --foo=bar
  789     1   501   0.0   1024  20 /usr/sbin/syslogd
";
    let procs = parse_ps(fixture);
    assert_eq!(procs.len(), 3);
    assert_eq!(procs[0].pid, 123);
    assert_eq!(procs[0].ppid, 1);
    assert_eq!(procs[0].uid, 501);
    assert_eq!(procs[0].name, "mdworker_shared");
    assert_eq!(procs[0].rss_bytes, 20480 * 1024);
    assert_eq!(procs[0].cpu_pct, 2.5);
    assert_eq!(procs[0].nice, 0);
    assert_eq!(
        procs[0].cmdline,
        "/usr/libexec/mdworker_shared -s mdworker -c MDSImporterWorker"
    );

    assert_eq!(procs[1].pid, 456);
    assert_eq!(procs[1].name, "Microsoft");
    assert!(procs[1].cmdline.contains("--type=renderer"));
    assert_eq!(procs[1].nice, 10);
    assert_eq!(procs[1].rss_bytes, 512000 * 1024);

    assert_eq!(procs[2].name, "syslogd");
}

#[test]
fn parse_ps_skips_malformed_lines() {
    let fixture = "garbage line\n  notapid 1 2 3 4 5 cmd\n  10 1 501 1.0 100 0 /bin/foo\n";
    let procs = parse_ps(fixture);
    assert_eq!(procs.len(), 1);
    assert_eq!(procs[0].pid, 10);
    assert_eq!(procs[0].name, "foo");
}

#[test]
fn parse_vm_stat_extracts_metrics() {
    let fixture = "\
Mach Virtual Memory Statistics: (page size of 16384 bytes)
Pages free:                               12345.
Pages active:                             67890.
Pages inactive:                           11111.
Pages speculative:                         2222.
Pages throttled:                              0.
Pages wired down:                         33333.
Pages purgeable:                           4444.
\"Translation faults\":                    555555.
Pages copy-on-write:                      1234.
Pages zero filled:                       999999.
Pages reactivated:                         1000.
Pages purged:                               500.
File-backed pages:                        22222.
Anonymous pages:                          77777.
Pages stored in compressor:               80000.
Pages occupied by compressor:             42000.
Decompressions:                            1234.
Compressions:                              5678.
Pageins:                                   9000.
Pageouts:                                  100.
Swapins:                                    10.
Swapouts:                                    5.
";
    let m = parse_vm_stat(fixture);
    assert_eq!(m.compressor_pages, 42000);
    assert_eq!(m.pageins, 9000);
    assert_eq!(m.pageouts, 100);
    assert_eq!(m.compressions, 5678);
    assert_eq!(m.decompressions, 1234);
}

#[test]
fn parse_memory_pressure_extracts_swaps() {
    let fixture = "\
The system has 8589934592 bytes (524288 pages with a page size of 16384).

Swapins: 1234
Swapouts: 5678
";
    assert_eq!(parse_memory_pressure(fixture), (1234, 5678));
}

#[test]
fn map_thermal_levels() {
    assert_eq!(map_thermal(0), ThermalLevel::Nominal);
    assert_eq!(map_thermal(1), ThermalLevel::Fair);
    assert_eq!(map_thermal(2), ThermalLevel::Serious);
    assert_eq!(map_thermal(3), ThermalLevel::Critical);
    assert_eq!(map_thermal(99), ThermalLevel::Nominal);
    assert_eq!(map_thermal(-1), ThermalLevel::Nominal);
}

#[test]
fn current_uid_matches_id_u() {
    let out = std::process::Command::new("id").arg("-u").output().unwrap();
    let expected: u32 = String::from_utf8_lossy(&out.stdout).trim().parse().unwrap();
    assert_eq!(current_uid(), expected);
}
