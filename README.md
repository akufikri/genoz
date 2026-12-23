# Genoz

Genoz adalah aplikasi pengurang beban modular untuk macOS yang ditulis dalam Rust dan ditargetkan ke MacBook Air M1 8GB. Daemon membaca telemetri OS, menjalankan kebijakan deterministik di `genoz-cortex`, membatasi prioritas dan duty cycle proses background milik user login, memberi prioritas pada renderer Microsoft Edge, serta menghentikan service database Homebrew yang tidak dipakai.

Semua aksi enforcement berjalan di user-space, dibatasi pada UID login, dan dapat dipulihkan. Kext `GenozAegis` hanya probe/load proof, bukan hook scheduler atau `vm_compressor`.

## Fitur

- Sampling telemetri macOS: proses via `ps`, memori via `vm_stat`, `memory_pressure`, `sysctl`, thermal via `NSProcessInfo.thermalState`, daya via `pmset`.
- Kebijakan deterministik tanpa ML: nama proses background, cap core, duty cycle, dan level memori.
- `mdworker_shared` boleh dikenai duty cycle `SIGSTOP`/`SIGCONT` dalam batas 20-100%.
- Proses background terpilih diberi `nice` 15 secara default.
- Thermal Serious/Critical memakai hysteresis 60 detik dan cap 0.5 core.
- Renderer Microsoft Edge diberi `nice` 10 saat RSS total >= 1500 MB atau thermal >= Serious.
- `genoz quench` menghentikan `mariadb`, `postgresql@15`, dan `redis` milik user lewat `brew services stop`.
- `genoz run-cmd` menjalankan program dengan nice 10 dan I/O throttle.
- `genoz lens` mengaudit proses Microsoft Edge dan bisa mengeluarkan JSON.
- `genoz doctor` memeriksa platform, tool, konfigurasi, thermal, dan status service.
- Kext `GenozAegis` (`com.genoz.aegis`) sudah bisa dibangun untuk `arm64e` dan memakai `_kmod_info` dengan start/stop valid.

## Arsitektur

Alur satu siklus daemon:

```text
pulse.sample()
  -> ember.update(thermal, hysteresis)
  -> mist.level(memory)
  -> cortex.decide_with_managed(...)
  -> veil.decide_renderer_actions(...)
  -> tempo.apply(actions)
```

Ringkasnya: `probe -> policy -> action`. Semua keputusan dibuat oleh `cortex` dari `Observation` + `Config`; `tempo` mengeksekusi aksi ke proses user login dan mencatat state asli untuk rollback.

### Modul

| Crate | Peran |
|---|---|
| `genoz-cortex` | Tipe data, `Config`, `Action`, dan kebijakan deterministik `decide_with_managed`. |
| `genoz-pulse` | Sampling proses, memori, thermal, baterai, dan UID login. |
| `genoz-ember` | Hysteresis thermal `ThermalGuard`. |
| `genoz-mist` | Klasifikasi level memori dan perhitungan rate memori. |
| `genoz-tempo` | Eksekusi `SetNice`/`RestoreNice`/`DutyCycle`/`RestoreDuty` dengan guard UID dan nama proses. |
| `genoz-flow` | Wrapper `run-cmd`: nice 10 dan `setiopolicy_np` I/O throttle. |
| `genoz-quench` | Stop dan cek status service Homebrew. |
| `genoz-lens` | Audit proses Microsoft Edge: klasifikasi, count, RSS, CPU, top process. |
| `genoz-veil` | Kebijakan prioritas renderer Microsoft Edge. |
| `genoz-cli` | Binary `genoz` dengan subcommand `daemon`, `doctor`, `lens`, `quench`, `run-cmd`. |

## Kebutuhan

- macOS arm64 (target utama MacBook Air M1 8GB).
- Rust toolchain stable dengan Cargo.
- `ps`, `vm_stat`, `memory_pressure`, `sysctl`, `pmset` (bawaan macOS).
- Homebrew untuk `genoz quench` dan status service.
- Xcode Command Line Tools untuk build kext (`clang`, `ld`, `xcrun`).
- Untuk build/load kext di Apple Silicon: security policy yang mengizinkan kext lokal dan approval user di System Settings.

## Build

Build seluruh workspace:

```bash
cargo build --release
```

Binary:

```text
target/release/genoz
```

Verifikasi versi:

```bash
./target/release/genoz --version
```

Output:

```text
genoz 0.1.0
```

Opsional, pasang ke PATH:

```bash
install -m 755 target/release/genoz /usr/local/bin/genoz
```

## Menjalankan

```bash
genoz daemon
genoz daemon --once
genoz daemon --dry-run
genoz daemon --once --dry-run
genoz daemon --config ~/.config/genoz/config.toml --poll-ms 500
genoz daemon --simulate-thermal serious
```

Daemon harus dijalankan sebagai user login. Jika dijalankan sebagai root, proses keluar dengan kode `2`:

```text
genoz: run as login user, not root
```

`--dry-run` tetap menghitung keputusan tetapi tidak mengeksekusi aksi. `--once` menjalankan satu siklus lalu keluar dan mencetak JSON observasi + aksi. Saat keluar normal atau menerima Ctrl-C, daemon memanggil restore untuk mengembalikan proses yang dikelola dan mengirim `SIGCONT`.

## Perintah CLI

### `genoz daemon`

| Flag | Arti |
|---|---|
| `--config PATH` | Memakai file konfigurasi tertentu. |
| `--poll-ms N` | Override interval sampling. |
| `--dry-run` | Hitung policy tanpa eksekusi aksi. |
| `--once` | Satu siklus lalu keluar. |
| `--simulate-thermal LEVEL` | Ganti input thermal dengan `nominal`, `fair`, `serious`, atau `critical`. |

### `genoz doctor`

Memeriksa OS/arch, UID non-root, ketersediaan `ps`, `sysctl`, `vm_stat`, `memory_pressure`, `brew`, level thermal, dan status service. Exit `0` jika semua cek lulus.

### `genoz lens`

```bash
genoz lens
genoz lens --seconds 5
genoz lens --seconds 5 --json
```

Mengaudit Microsoft Edge: jumlah proses, total RSS MB, rata-rata CPU, grup `browser`/`renderer`/`gpu`/`utility`/`crashpad`/`other`, dan top 10 proses. `--json` mengeluarkan laporan JSON.

### `genoz quench`

```bash
genoz quench
```

Menghentikan service di `services.stop` (default `mariadb`, `postgresql@15`, `redis`) dengan `brew services stop`, lalu menampilkan status. Tidak memakai `sudo`. Exit `1` jika masih ada service yang berjalan.

Rollback:

```bash
brew services start mariadb postgresql@15 redis
```

### `genoz run-cmd`

```bash
genoz run-cmd -- rsync -a src/ backup/
```

Menjalankan program tanpa shell, dengan nice dari `wrapper.nice` (default 10) dan `setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_PROCESS, IOPOL_THROTTLE)`.

## Konfigurasi

Path default:

```text
~/.config/genoz/config.toml
```

Jika file belum ada, Genoz membuat konfigurasi default. Konfigurasi TOML yang dibuat kira-kira:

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

### Perhitungan duty cycle

- Proses background dipilih hanya jika UID proses == UID login dan namanya ada di `background.names`.
- Total core background dihitung dari jumlah `%cpu` proses terpilih dibagi 100.
- Cap core = `serious_bg_core_cap` (0.5) saat effective thermal >= Serious, selain itu `max_bg_cores` (1.0).
- Jika total core > cap: `duty = floor(cap / bg_cores * 100)`, di-clamp `20..100`; jika tidak, `duty = 100`.
- Memory `Warn` membatasi duty maksimum 40; `Critical` maksimum 25.
- Duty cycle hanya dijadwalkan untuk nama di `duty_cycle_names`, dan guard eksekusi hanya menerima UID login + nama literal `mdworker_shared`.

### Level memori

- `Critical`: `free_pct < 20` atau `compressor_pages >= compressor_pages_critical`.
- `Warn`: `free_pct < free_warn_pct` atau `compressor_pages >= compressor_pages_warn`.
- `Normal`: selain itu.

## Keamanan dan permission

- Tidak ada penggunaan `sudo` di kode Genoz. Daemon menolak UID 0.
- Seleksi proses selalu membandingkan UID proses dengan UID login saat ini.
- `tempo` memverifikasi ulang UID dan nama proses lewat `ps` sebelum `SIGSTOP` dan sebelum `SIGCONT`.
- `SIGSTOP` hanya untuk `mdworker_shared` milik user login; proses background lain hanya mendapat nice.
- Jika verifikasi gagal atau PID tidak lagi valid, PID di-drop dan tidak dipaksa.
- Semua restore memakai `SIGCONT`, bukan kill.
- Kegagalan perintah eksternal (`ps`, `sysctl`, `pmset`, `brew`, `vm_stat`, `memory_pressure`) dilaporkan sebagai error/log, bukan panic.
- Kext hanya probe/load proof; tidak ada hook scheduler, `vm_compressor`, atau enforcement di kernel.

## GenozAegis kext

Lokasi source dan build:

```text
kernel/aegis/src/GenozAegis.cpp
kernel/aegis/GenozAegis.kext/Contents/Info.plist
kernel/aegis/build.sh
kernel/aegis/build/GenozAegis.kext
```

Build:

```bash
bash kernel/aegis/build.sh
```

Binary dibangun untuk `arm64e`:

```bash
clang -arch arm64e -mkernel -fapple-kext ...
ld -arch arm64e -kext -o ...
```

Kontrak penting:

- `KMOD_EXPLICIT_DECL` harus memakai fungsi start/stop valid (`genoz_kmod_start`, `genoz_kmod_stop`), bukan `0, 0`. Jika `start` NULL, kernel menolak load dengan `NULL module start pointer`.
- Binary wajib memiliki simbol `_kmod_info`.
- `Info.plist` wajib memuat `OSBundleLibraries` untuk `com.apple.kpi.bsd`, `com.apple.kpi.iokit`, `com.apple.kpi.libkern`, dan `com.apple.kpi.mach` versi `9.0.0`.
- Ownership bundle saat load harus `root:wheel`.

Diagnostik:

```bash
kmutil print-diagnostics --bundle-path "$PWD/kernel/aegis/build/GenozAegis.kext"
```

Load setelah build dan chown:

```bash
sudo chown -R root:wheel kernel/aegis/build/GenozAegis.kext
sudo kmutil load --bundle-path "$PWD/kernel/aegis/build/GenozAegis.kext" -v
```

Jika muncul:

```text
Extension with identifiers com.genoz.aegis not approved to load. Please approve using System Settings.
```

Approve lewat **System Settings → Privacy & Security → Allow kernel extension**, reboot bila diminta, lalu ulangi `kmutil load`. Build ulang yang mengubah binary dapat meminta approval ulang karena hash berubah.

Verifikasi:

```bash
kmutil showloaded | grep com.genoz.aegis
ioreg -l -w0 | grep -i genoz_version
```

Saat kext start, ia menetapkan property `genoz_version = "0.1.0"`. Unload:

```bash
sudo kmutil unload -b com.genoz.aegis
```

Risiko: kext lokal tanpa signing identity tidak layak didistribusikan, approval AuxKC bisa hilang setelah update macOS, dan mengubah boot security menurunkan jaminan keamanan mesin.

## Pengujian

```bash
cargo test --workspace
```

Cakupan test mencakup parsing telemetri, klasifikasi memori, hysteresis thermal, kebijakan duty/nice/thermal/memory, guard UID/nama, audit lens, wrapper, quench, dan CLI.

## Struktur repo

```text
.
├── Cargo.toml
├── apps/genoz-cli/       # binary genoz
├── modules/              # crate cortex, pulse, ember, mist, tempo, flow, quench, lens, veil
├── kernel/aegis/         # source, plist, dan build script kext GenozAegis
└── specs/policy/         # invariant kebijakan
```

Folder `docs/` berisi catatan desain lokal dan di-exclude dari repository GitHub melalui `.gitignore`.

## Batasan saat ini

- Enforcement hanya user-space; kext belum memberi hook kernel.
- Duty cycle hanya untuk `mdworker_shared` milik user login.
- Test dan verifikasi runtime dilakukan di macOS arm64 M1; dukungan platform lain tidak diklaim.
- `genoz lens` dan `genoz doctor` bergantung pada tool macOS (`ps`, `vm_stat`, `memory_pressure`, `sysctl`, `pmset`, `brew`).
- Approval kext dan load kernel bergantung pada kebijakan security mesin dan tidak dapat diotomasi penuh.

## Lisensi

MIT, sesuai metadata `Cargo.toml`.
