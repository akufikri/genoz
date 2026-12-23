# TRD — Genoz

## Arsitektur

Genoz terdiri dari satu binary CLI `genoz` dan kumpulan crate domain yang dipisahkan berdasarkan tanggung jawab. `genoz-cortex` adalah inti kebijakan murni tanpa efek samping; crate lain menyediakan probe, klasifikasi, dan eksekutor aksi. CLI merangkai semuanya menjadi daemon, perintah audit, wrapper, dan operasi service.

### Crate dependency graph

Arah `A → B` berarti crate `A` bergantung pada crate `B`.

```text
genoz-pulse  ──► genoz-cortex
genoz-ember  ──► genoz-cortex
genoz-mist   ──► genoz-cortex
genoz-tempo  ──► genoz-cortex
genoz-flow   ──► genoz-cortex
genoz-quench ──► genoz-cortex
genoz-lens   ──► genoz-cortex
genoz-lens   ──► genoz-pulse
genoz-veil   ──► genoz-cortex
apps/genoz-cli ──► cortex, pulse, ember, mist, tempo, flow, quench, lens, veil
```

### Peran crate

- `genoz-cortex`: tipe domain murni dan rule engine deterministik (`decide`, `decide_with_managed`). Menyimpan definisi `Config` dengan section `general`, `background`, `memory`, `thermal`, `browser`, `wrapper`, `services`.
- `genoz-pulse`: sampler telemetri OS melalui `ps`, `vm_stat`, `memory_pressure`, `sysctl kern.memorystatus_level`, `pmset -g batt`, `sysctl vm.swapusage`, dan Objective-C runtime `NSProcessInfo.thermalState`.
- `genoz-ember`: guard hysteresis thermal; state Serious dipertahankan selama `exit_hysteresis_s` (default 60 detik) sebelum boleh turun.
- `genoz-mist`: klasifikasi level memori Normal/Warn/Critical serta perhitungan rate halaman/compressor per detik.
- `genoz-tempo`: kontrol prioritas CPU dan duty cycle melalui `setpriority` dan `SIGSTOP`/`SIGCONT`, hanya untuk `mdworker_shared` milik user login; memverifikasi ulang UID dan nama lewat `ps` sebelum setiap signal; `restore_all` saat exit atau Ctrl-C.
- `genoz-flow`: implementasi `genoz run-cmd -- <program> [args...]`; mengeksekusi program langsung tanpa shell, dengan nice 10 dan `setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_PROCESS, IOPOL_THROTTLE)`.
- `genoz-quench`: menghentikan service database Homebrew milik user (`brew services stop`) dan membaca status dari `brew services list`; tidak pernah memakai `sudo`.
- `genoz-lens`: audit proses Microsoft Edge untuk `genoz lens [--seconds N] [--json]`.
- `genoz-veil`: layer prioritas renderer browser; `SetNice` ke nice 10 untuk renderer milik user saat total RSS renderer Edge >= 1500MB atau thermal >= Serious, selain itu `RestoreNice`; tidak kill dan tidak `SIGSTOP` browser.

## Data flow

Alur utama daemon adalah `probe → policy → action`.

1. **Probe**: `genoz-pulse` mengambil sampel proses, memori, swap, daya/baterai, dan thermal state. `genoz-mist` mengubah metrik memori menjadi level dan rate. `genoz-ember` menerapkan hysteresis pada thermal.
2. **Policy**: `genoz-cortex` menerima `Config`, sampel, dan state proses yang sedang dikelola. `decide` dipakai untuk keputusan awal; `decide_with_managed` memperhitungkan PID yang sudah dikelola untuk menghasilkan `RestoreDuty`/aksi lain.
3. **Action**: eksekutor menerapkan keputusan:
   - `genoz-tempo`: `setpriority`, duty cycle `SIGSTOP`/`SIGCONT`, restore.
   - `genoz-veil`: `SetNice`/`RestoreNice` untuk renderer Edge.
   - `genoz-quench`: stop service database.
   - `genoz-flow`: wrapper proses sekali jalan.
4. **Observability**: transisi state ditulis ke stderr. `--dry-run` menjalankan probe dan policy tanpa mengeksekusi aksi. Saat daemon berhenti atau menerima Ctrl-C, `restore_all` mengirim `SIGCONT` ke proses yang dikelola.

## Kebijakan

Aturan yang direpresentasikan oleh `genoz-cortex` dan dieksekusi oleh modul aksi:

1. Proses background hanya dipilih jika `uid == current login uid` dan `name` ada di `background.names`. Proses root/sistem tidak pernah menjadi target aksi.
2. Proses background terpilih mendapat `SetNice(background.nice)` dengan default 15.
3. Duty cycle hanya untuk proses yang namanya ada di `duty_cycle_names` (default `mdworker_shared`).
   - `bg_cores = sum(cpu_pct) / 100`
   - `cap_cores = serious_bg_core_cap` (0.5) jika effective thermal >= Serious; selain itu `max_bg_cores` (1.0)
   - Jika `bg_cores > cap_cores`, `duty = floor(cap_cores / bg_cores * 100)` lalu di-clamp ke `[20, 100]`; jika tidak, `duty = 100`.
   - Memory Warn membatasi duty maksimum 40; memory Critical membatasi duty maksimum 25.
4. `RestoreDuty` dikirim jika PID yang sebelumnya dikelola tidak lagi terpilih.
5. Aksi browser hanya dilakukan oleh `genoz-veil`.
6. Signal tidak pernah dikirim ke proses dengan UID lain.
7. Restore selalu mengirim `SIGCONT`.

## Skema konfigurasi

Lokasi default: `~/.config/genoz/config.toml`. Jika file belum ada, Genoz menulis konfigurasi default berikut.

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

| Section | Field | Fungsi |
|---|---|---|
| `general` | `poll_ms` | Interval sampling daemon dalam milidetik. |
| `background` | `names`, `duty_cycle_names`, `nice`, `max_bg_cores` | Seleksi proses background, nama yang boleh di-duty-cycle, nice, dan batas core normal. |
| `memory` | `free_warn_pct`, `compressor_pages_warn`, `compressor_pages_critical` | Ambang klasifikasi level memori. |
| `thermal` | `serious_bg_core_cap`, `exit_hysteresis_s` | Cap core saat thermal Serious dan waktu hysteresis keluar. |
| `browser` | `process_match`, `rss_total_warn_mb`, `renderer_nice` | Pencocokan Edge, ambang RSS, dan nice renderer. |
| `wrapper` | `nice` | Nice untuk proses `run-cmd`. |
| `services` | `stop` | Daftar service Homebrew yang dihentikan `quench`. |

## CLI spec

| Perintah | Flag | Perilaku |
|---|---|---|
| `genoz daemon` | `--config PATH`, `--poll-ms N`, `--dry-run`, `--once`, `--simulate-thermal nominal|fair|serious|critical` | Menjalankan loop sampling/policy/action. `--dry-run` tidak mengeksekusi aksi; `--once` satu siklus; `--simulate-thermal` mengganti input thermal untuk pengujian. |
| `genoz doctor` | — | Pemeriksaan runtime dan konfigurasi. |
| `genoz lens` | `--seconds N`, `--json` | Audit proses Microsoft Edge; klasifikasi, jumlah, RSS MB, avg CPU%, top 10. |
| `genoz quench` | — | Menghentikan service database milik user lewat `brew services stop` dan melaporkan status. |
| `genoz run-cmd` | `-- <program> [args...]` | Menjalankan program langsung dengan nice 10 dan I/O throttle. |
| `genoz --version` | — | Mencetak `0.1.0`. |

Daemon menolak dijalankan sebagai root: exit code `2` dengan pesan `genoz: run as login user, not root`.

## Permission dan error model

- Seleksi proses selalu memeriksa UID proses terhadap UID login saat ini; proses UID lain, root, dan sistem tidak masuk kandidat aksi.
- `EPERM` pada proses root/sistem diabaikan atau tidak dipilih; tidak boleh menyebabkan panic.
- Sebelum setiap signal, `genoz-tempo` memverifikasi ulang UID dan nama proses melalui `ps`.
- Signal hanya dikirim ke proses milik UID login; restore selalu menggunakan `SIGCONT`.
- Perintah eksternal yang gagal (`ps`, `sysctl`, `pmset`, `brew`, `vm_stat`, `memory_pressure`) ditangani sebagai error/log, bukan panic.
- Tidak ada penggunaan `sudo`; `genoz quench` hanya menghentikan service milik user.
- Konfigurasi yang tidak valid atau tidak dapat dibaca dilaporkan sebagai error; daemon tidak boleh menganggap aksi berhasil tanpa eksekusi.

## Platform API

| API/Perintah | Penggunaan |
|---|---|
| `ps` | Daftar proses, PID, UID, nama, CPU, RSS; verifikasi ulang sebelum signal. |
| `vm_stat` | Metrik halaman memori untuk `genoz-mist`. |
| `memory_pressure` | Sinyal tekanan memori tambahan. |
| `sysctl kern.memorystatus_level` | Level memori sistem. |
| `sysctl vm.swapusage` | Pemakaian swap dan swapouts. |
| `pmset -g batt` | Status daya/baterai. |
| Objective-C runtime `NSProcessInfo.thermalState` | Thermal state: 0 Nominal, 1 Fair, 2 Serious, 3 Critical. |
| `libc::setpriority` | Mengatur nice proses dan wrapper. |
| `libc::kill` | `SIGSTOP`/`SIGCONT` untuk duty cycle dan restore. |
| `setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_PROCESS, IOPOL_THROTTLE)` | Throttle I/O untuk proses `run-cmd`. |
| `brew services stop` / `brew services list` | Stop service database dan laporan status. |

## Batas kext

`GenozAegis` (`com.genoz.aegis`) di `kernel/aegis` hanya membuktikan jalur build/load/telemetry: membuat IORegistry property `genoz_version = "0.1.0"` dan IOLog saat start/stop. Tidak ada hook scheduler atau `vm_compressor`. Enforcement tetap di user-space. Detail build, load gate, dan risiko ada di `docs/KERNEL.md`.

## Batas Rattle

Rattle tidak dijalankan di mesin ini. Rattle hanya mendukung x86-64 Linux dan build-nya membutuhkan resource yang tidak tersedia di MacBook Air M1 8GB dengan disk hampir penuh. Kontrak kebijakan yang portabel ke spec Rattle disimpan di `specs/policy/invariants.md`; status dan bootstrap plan ada di `docs/RATTLE.md`.

## Batasan browser

`genoz-veil` hanya mengubah nice renderer milik user dan dapat memulihkannya. User-space tidak dapat memaksa browser membuang tab background dari RAM; tab discard membutuhkan extension atau CDP dan tidak dilakukan pada fase ini.
