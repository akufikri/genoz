# 🧬 GenOz

Genoz is a modular, Rust-based resource management tool for macOS. It monitors system telemetry and applies deterministic policies to help manage background workloads, particularly on Macs with limited memory.

The long-term goal is to support the full range of Mac computers. Development starts with Apple Silicon M1 devices, particularly the 8 GB MacBook Air, and will expand to other Apple Silicon and Intel Macs as compatibility is verified.

## Compatibility

| Device family | Status |
| --- | --- |
| MacBook Air M1, 8 GB | Primary development and runtime test target |
| Other M1 Macs | Intended target; broader model coverage remains unverified |
| Later Apple Silicon Macs | Planned; compatibility testing required |
| Intel Macs | Planned; architecture-specific validation required |

Genoz currently targets macOS arm64. Support for every Mac model and macOS version has not yet been verified.

## Features

- **System telemetry** — Samples processes with `ps`, memory with `vm_stat`, `memory_pressure`, and `sysctl`, thermal state with `NSProcessInfo.thermalState`, and power information with `pmset`.
- **Deterministic policies** — Uses explicit rules for background process names, CPU core budgets, duty cycles, and memory levels.
- **Background workload control** — Assigns a default nice value of 15 to selected background processes. Eligible `mdworker_shared` processes can be duty-cycled with `SIGSTOP` and `SIGCONT` within a 20–100% range.
- **Thermal management** — Applies a 0.5-core background budget at Serious or Critical thermal levels, with a 60-second exit hysteresis by default.
- **Edge process management** — Applies a nice value of 10 to Microsoft Edge renderers when total RSS reaches 1,500 MB or the effective thermal state is Serious or higher.
- **Service management** — `genoz quench` stops configured Homebrew services, including MariaDB, PostgreSQL 15, and Redis by default.
- **Command wrapper** — `genoz run-cmd` runs a command with a configurable nice value and disk I/O throttling.
- **Diagnostics** — `genoz lens` audits Edge processes and supports JSON output. `genoz doctor` checks the environment and service status.

All runtime enforcement operates in user space and is restricted to processes owned by the logged-in user. The optional `GenozAegis` kernel extension is a build and load proof of concept. It does not hook the scheduler or `vm_compressor`.

## Architecture

A daemon cycle follows this sequence

```text
pulse.sample()
  -> ember.update(thermal, hysteresis)
  -> mist.level(memory)
  -> cortex.decide_with_managed(...)
  -> veil.decide_renderer_actions(...)
  -> tempo.apply(actions)
```

The telemetry layer collects observations, the policy layer evaluates them against configuration, and the execution layer applies actions. `tempo` records the original state of managed processes for restoration.

### Crates

| Crate | Responsibility |
| --- | --- |
| `genoz-cortex` | Shared types, configuration, actions, and deterministic policy decisions. |
| `genoz-pulse` | Process, memory, thermal, battery, and login UID sampling. |
| `genoz-ember` | Thermal state hysteresis through `ThermalGuard`. |
| `genoz-mist` | Memory classification and memory rate calculations. |
| `genoz-tempo` | Executes nice and duty-cycle actions with UID and process-name checks. |
| `genoz-flow` | Implements the command wrapper and disk I/O throttling. |
| `genoz-quench` | Stops and checks Homebrew services. |
| `genoz-lens` | Classifies Edge processes and reports process count, RSS, and CPU usage. |
| `genoz-veil` | Defines Edge renderer priority policies. |
| `genoz-cli` | Provides the `genoz` command-line interface. |

## Requirements

- macOS on Apple Silicon for the currently targeted build.
- The stable Rust toolchain with Cargo.
- macOS utilities `ps`, `vm_stat`, `memory_pressure`, `sysctl`, and `pmset`.
- Homebrew for service management and service status checks.
- Xcode Command Line Tools for the optional kernel extension build (`clang`, `ld`, and `xcrun`).

## Build

Clone the repository and build the workspace from its root directory.

```bash
git clone https://github.com/akufikri/genoz.git
cd genoz
cargo build --release
```

The binary is written to `target/release/genoz`.

```bash
./target/release/genoz --version
```

Example output

```text
genoz 0.1.0
```

To install the binary in a directory on your PATH, you can use a user-owned directory such as `~/.local/bin`.

```bash
mkdir -p ~/.local/bin
install -m 755 target/release/genoz ~/.local/bin/genoz
export PATH="$HOME/.local/bin:$PATH"
```

Add the PATH export to your shell profile if needed.

## Quick start

Start with a dry run to inspect decisions before enabling actions.

```bash
genoz doctor
genoz daemon --once --dry-run
```

Run the daemon as the logged-in user.

```bash
genoz daemon
```

Additional examples

```bash
genoz daemon --once
genoz daemon --dry-run
genoz daemon --config ~/.config/genoz/config.toml --poll-ms 500
genoz daemon --simulate-thermal serious
```

The daemon rejects root execution with exit code 2 and the following message

```text
genoz: run as login user, not root
```

`--dry-run` computes decisions without executing actions. `--once` performs one cycle and prints observations and actions as JSON. On normal exit or Ctrl-C, the daemon restores managed process state and sends `SIGCONT` where applicable.

## CLI reference

### `genoz daemon`

| Flag | Description |
| --- | --- |
| `--config PATH` | Use a specific configuration file. |
| `--poll-ms N` | Override the sampling interval in milliseconds. |
| `--dry-run` | Evaluate policies without executing actions. |
| `--once` | Run one cycle and exit. |
| `--simulate-thermal LEVEL` | Override the thermal input with `nominal`, `fair`, `serious`, or `critical`. |

### `genoz doctor`

Checks the OS and architecture, non-root UID, required utilities, Homebrew availability, thermal state, and service status. Exits with code 0 when all checks pass.

### `genoz lens`

```bash
genoz lens
genoz lens --seconds 5
genoz lens --seconds 5 --json
```

Reports Edge process count, total RSS in MB, average CPU usage, process groups (`browser`, `renderer`, `gpu`, `utility`, `crashpad`, and `other`), and the top 10 processes. Use `--json` for machine-readable output.

### `genoz quench`

```bash
genoz quench
```

Stops services listed in `services.stop` using `brew services stop` and reports their status. The command does not use `sudo`. It exits with code 1 if any configured service remains running.

To restart the default services, run

```bash
brew services start mariadb
brew services start postgresql@15
brew services start redis
```

### `genoz run-cmd`

```bash
genoz run-cmd -- rsync -a src/ backup/
```

Runs a program directly without a shell, using `wrapper.nice` (10 by default) and `setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_PROCESS, IOPOL_THROTTLE)`.

## Configuration

The default configuration path is `~/.config/genoz/config.toml`. Genoz creates a default configuration when the file does not exist.

```toml
[general]
poll_ms = 500

[background]
names = ["mdworker_shared", "mds", "mds_stores", "backupd"]
duty_cycle_names = ["mdworker_shared"]
nice = 15
max_bg_cores = 1.0

[memory]
free_warn_pct = 30.0
compressor_pages_warn = 120000
compressor_pages_critical = 160000

[thermal]
serious_bg_core_cap = 0.5
exit_hysteresis_s = 60

[browser]
process_match = ["Microsoft Edge"]
rss_total_warn_mb = 1500
renderer_nice = 10

[wrapper]
nice = 10

[services]
stop = ["mariadb", "postgresql@15", "redis"]
```

### Duty-cycle calculation

1. Select background processes whose UID matches the logged-in user and whose names appear in `background.names`.
2. Estimate total core usage by dividing the sum of their CPU percentages by 100.
3. Use `serious_bg_core_cap` at Serious or higher effective thermal states. Otherwise, use `max_bg_cores`.
4. When usage exceeds the budget, calculate `floor(cap / bg_cores * 100)` and clamp the result to 20–100%. Otherwise, use 100%.
5. Limit the duty cycle to 40% in the Warn memory state and 25% in the Critical state.

Duty cycling is scheduled only for names in `duty_cycle_names`. The execution guard currently permits only `mdworker_shared` owned by the logged-in user.

### Memory levels

| Level | Condition |
| --- | --- |
| Critical | `free_pct < 20` or `compressor_pages >= compressor_pages_critical` |
| Warn | `free_pct < free_warn_pct` or `compressor_pages >= compressor_pages_warn` |
| Normal | Neither threshold is met |

## Safety and permissions

- The daemon refuses to run as root. Normal runtime operations do not invoke `sudo`.
- Process selection checks the logged-in user's UID. Before sending `SIGSTOP` or `SIGCONT`, `tempo` rechecks the UID and process name using `ps`.
- Only `mdworker_shared` may be paused. Other selected background processes receive nice adjustments.
- If a PID is invalid or verification fails, it is dropped from management.
- Restoration uses `SIGCONT` for paused processes. Genoz does not kill managed processes.
- External command failures are reported through errors or logs.
- The kernel extension is experimental and provides no kernel-level enforcement.

Review the configured service list before running `genoz quench`, since stopping a service can interrupt applications using it.

## Experimental GenozAegis kernel extension

The optional `GenozAegis` extension (`com.genoz.aegis`) is a build and load proof of concept. The current build targets `arm64e`. Loading it is unnecessary for the user-space daemon.

### Files

```text
kernel/aegis/src/GenozAegis.cpp
kernel/aegis/GenozAegis.kext/Contents/Info.plist
kernel/aegis/build.sh
kernel/aegis/build/GenozAegis.kext
```

### Build and inspect

```bash
bash kernel/aegis/build.sh
kmutil print-diagnostics --bundle-path "$PWD/kernel/aegis/build/GenozAegis.kext"
```

The build uses `clang -arch arm64e -mkernel -fapple-kext` and `ld -arch arm64e -kext`. The bundle must include the `_kmod_info` symbol and valid start and stop functions in `KMOD_EXPLICIT_DECL`. Its `Info.plist` must declare the required BSD, IOKit, libkern, and Mach KPI libraries.

### Loading and unloading

Loading a local kernel extension requires administrative privileges and a compatible macOS security policy. Changing startup security settings reduces system security guarantees. Use a dedicated test machine if you choose to experiment with the extension. Approval requirements vary by Mac and macOS version.

For an authorized test environment that already permits local extensions, the existing build workflow uses

```bash
sudo chown -R root:wheel kernel/aegis/build/GenozAegis.kext
sudo kmutil load --bundle-path "$PWD/kernel/aegis/build/GenozAegis.kext" -v
```

If macOS requests approval, follow the system prompt in System Settings → Privacy & Security and restart if requested. A rebuilt binary may require approval again.

Verify the loaded extension and version property

```bash
kmutil showloaded | grep com.genoz.aegis
ioreg -l -w0 | grep -i genoz_version
```

The extension sets `genoz_version` to `0.1.0` when it starts. To unload it

```bash
sudo kmutil unload -b com.genoz.aegis
```

Local unsigned builds are unsuitable for general distribution. macOS updates may invalidate approvals. Broader compatibility and a production distribution strategy remain open work.

## Testing

```bash
cargo test --workspace
```

Tests cover telemetry parsing, memory classification, thermal hysteresis, policy decisions, UID and process-name guards, Edge auditing, command wrapping, service management, and CLI behavior.

Runtime verification has been performed on Apple Silicon M1. Additional Mac models and macOS versions require testing before support can be claimed.

## Repository structure

```text
.
├── Cargo.toml
├── apps/genoz-cli/     # CLI binary
├── modules/           # Resource management crates
├── kernel/aegis/      # Experimental kernel extension
└── specs/policy/      # Policy invariants
```

The local `docs/` directory contains design notes and is excluded from the GitHub repository through `.gitignore`.

## Current limitations

- Runtime enforcement is limited to user space.
- Duty cycling is limited to eligible `mdworker_shared` processes owned by the logged-in user.
- Intel Macs and other Apple Silicon generations have not yet been verified.
- Diagnostics depend on macOS utilities and, for service checks, Homebrew.
- Kernel extension approval and loading depend on the machine's security policy and may require manual interaction.

## License

MIT, as specified in `Cargo.toml`.
