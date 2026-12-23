# Genoz

Genoz adalah aplikasi pengurang beban modular untuk macOS yang ditulis dalam Rust dan ditargetkan ke MacBook Air M1 8GB. Daemon membaca telemetri OS, menjalankan kebijakan deterministik di `genoz-cortex`, membatasi prioritas/duty cycle proses background milik user login, mengaudit dan memberi prioritas pada renderer Microsoft Edge, serta menghentikan service database Homebrew yang tidak dipakai. Semua aksi user-space, dibatasi pada UID login, dan dapat dipulihkan.

## Dokumentasi

- [PRD](docs/PRD.md) — masalah, tujuan, pengguna, use case, metrik, dan constraint.
- [TRD](docs/TRD.md) — arsitektur, dependency graph, alur data, skema konfigurasi, CLI, permission, dan platform API.
- [Architecture](docs/ARCHITECTURE.md) — flowchart probe → policy → action dan tabel modul.
- [Modules](docs/MODULES.md) — daftar modul, crate, fungsi, dan status.
- [Operations](docs/OPERATIONS.md) — konfigurasi, semua perintah `genoz`, log, rollback, dan uninstall.
- [Audit](docs/AUDIT.md) — temuan baseline dengan pemisahan terbukti vs hipotesis.
- [Kernel](docs/KERNEL.md) — `GenozAegis` probe/load proof, batas kext, build/load/verify, dan risiko.
- [Rattle](docs/RATTLE.md) — status, batas platform, dan rencana bootstrap verifikasi formal.
- [Policy invariants](specs/policy/invariants.md) — enam invariant kebijakan yang portabel ke spec Rattle.

## Status singkat

- CLI: `genoz` versi `0.1.0`.
- Modul user-space: `cortex`, `pulse`, `ember`, `mist`, `tempo`, `flow`, `quench`, `lens`, `veil` berstatus implemented.
- Kext `GenozAegis`: probe/load proof; tidak memiliki hook scheduler atau `vm_compressor`.
- Rattle: not run; hanya x86-64 Linux dan resource build tidak tersedia di mesin ini.
