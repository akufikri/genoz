# Architecture — Genoz

## Alur utama

Daemon menjalankan siklus `probe → policy → action`. `genoz-cortex` tidak melakukan I/O; probe dan eksekutor berada di crate terpisah.

```mermaid
flowchart LR
    subgraph Probe
        PULSE[genoz-pulse<br/>ps, vm_stat, memory_pressure,<br/>sysctl, pmset, NSProcessInfo]
        EMBER[genoz-ember<br/>thermal hysteresis]
        MIST[genoz-mist<br/>memory level + rates]
    end

    subgraph Policy
        CORTEX[genoz-cortex<br/>Config + decide / decide_with_managed]
    end

    subgraph Action
        TEMPO[genoz-tempo<br/>setpriority, SIGSTOP/SIGCONT, restore]
        VEIL[genoz-veil<br/>SetNice / RestoreNice renderer]
        QUENCH[genoz-quench<br/>brew services stop]
        FLOW[genoz-flow<br/>run-cmd]
    end

    PULSE --> EMBER
    PULSE --> MIST
    PULSE --> CORTEX
    EMBER --> CORTEX
    MIST --> CORTEX
    CORTEX --> TEMPO
    CORTEX --> VEIL
    CORTEX --> QUENCH
    CORTEX --> FLOW
    TEMPO --> LOG[(stderr transitions)]
    VEIL --> LOG
    QUENCH --> LOG
```

`genoz-lens` memakai `genoz-pulse` dan `genoz-cortex` untuk audit Microsoft Edge. `genoz-cli` merangkai semua crate dan mengelola lifecycle daemon, termasuk `restore_all` saat exit atau Ctrl-C.

## Tabel modul

| Modul | Crate | Peran | Batas |
|---|---|---|---|
| Cortex | `genoz-cortex` | Tipe domain murni, `Config`, rule engine `decide`/`decide_with_managed`. | Tanpa I/O dan tanpa signal. |
| Pulse | `genoz-pulse` | Sampling proses, memori, swap, daya, thermal state. | Hanya membaca telemetri OS. |
| Ember | `genoz-ember` | Hysteresis thermal; Serious ditahan `exit_hysteresis_s` (60s). | Tidak mengeksekusi aksi. |
| Mist | `genoz-mist` | Klasifikasi memori Normal/Warn/Critical dan rate memori per detik. | Tidak mengeksekusi aksi. |
| Tempo | `genoz-tempo` | Nice dan duty cycle `mdworker_shared` milik user; restore `SIGCONT`. | Tidak menyentuh UID lain/root; verifikasi `ps` sebelum signal. |
| Flow | `genoz-flow` | Wrapper `genoz run-cmd` dengan nice 10 dan I/O throttle. | Eksekusi langsung tanpa shell. |
| Quench | `genoz-quench` | Stop service database Homebrew milik user. | Tanpa `sudo`; rollback manual via `brew services start`. |
| Lens | `genoz-lens` | Audit proses Microsoft Edge dan laporan top 10. | Tidak mengubah proses. |
| Veil | `genoz-veil` | Nice renderer Edge saat RSS >= 1500MB atau thermal >= Serious; restore nice. | Tidak kill/SIGSTOP browser; tidak dapat memaksa tab discard. |
| Aegis | `kernel/aegis` | Probe/load proof kext `GenozAegis`. | Hanya `genoz_version` di IORegistry dan IOLog; tanpa hook scheduler/compressor. |
| Rattle | eksternal | Verifikasi formal untuk x86-64 Linux. | Tidak dijalankan di mesin ini. |

## Batas kepercayaan

- Proses dengan UID selain UID login bukan kandidat aksi, termasuk proses root/sistem.
- Semua aksi CPU/priority dibatasi pada proses milik user login.
- `genoz-cortex` deterministik dan menjadi satu-satunya sumber keputusan; eksekutor hanya menjalankan keputusan.
- Keamanan pemulihan bergantung pada `restore_all` dan `SIGCONT` saat proses berhenti atau menerima Ctrl-C.
- Kext tidak dipakai untuk enforcement; XNU patch tidak dilakukan pada fase ini.
- Tab discard browser berada di luar batas user-space dan tidak dilakukan.
