# Modules — Genoz

| Module | Fungsi | Crate | Status |
|---|---|---|---|
| cortex | Tipe domain murni, `Config`, rule engine deterministik `decide` dan `decide_with_managed`. | `genoz-cortex` | implemented |
| pulse | Sampler telemetri OS: proses, memori, swap, daya, dan thermal state. | `genoz-pulse` | implemented |
| ember | Thermal hysteresis guard; state Serious ditahan selama `exit_hysteresis_s` (60s). | `genoz-ember` | implemented |
| mist | Klasifikasi level memori Normal/Warn/Critical dan rate pageins/pageouts/compressions/decompressions per detik. | `genoz-mist` | implemented |
| tempo | Kontrol prioritas CPU dan duty cycle `mdworker_shared` milik user dengan `setpriority` dan `SIGSTOP`/`SIGCONT`; `restore_all` saat exit/Ctrl-C. | `genoz-tempo` | implemented |
| flow | Wrapper `genoz run-cmd -- <program> [args...]`; nice 10 dan `setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_PROCESS, IOPOL_THROTTLE)`; eksekusi langsung tanpa shell. | `genoz-flow` | implemented |
| quench | Stop service database Homebrew milik user (`brew services stop`) dan laporan status `brew services list`; tanpa `sudo`. | `genoz-quench` | implemented |
| lens | Audit proses Microsoft Edge: klasifikasi browser/renderer/gpu/utility/crashpad/other, jumlah, RSS MB, avg CPU%, top 10. | `genoz-lens` | implemented |
| veil | Layer prioritas renderer Edge: `SetNice` nice 10 saat total RSS renderer >= 1500MB atau thermal >= Serious; selain itu `RestoreNice`. | `genoz-veil` | implemented |
| aegis | Probe/load proof kext `GenozAegis` (`com.genoz.aegis`); set IORegistry `genoz_version = "0.1.0"` dan IOLog start/stop. | `kernel/aegis` (`GenozAegis.kext`) | probe/load proof |
| Rattle | Verifikasi formal kebijakan scheduler pada x86-64 Linux; belum dijalankan di mesin ini. | eksternal (bukan crate proyek) | not run |

Catatan: semua modul user-space berstatus `implemented`; `aegis` hanya membuktikan jalur build/load/telemetry dan tidak memiliki hook scheduler/`vm_compressor`; Rattle tidak dijalankan pada fase ini. CLI `apps/genoz-cli` bergantung pada seluruh crate user-space.
