# PRD — Genoz

## Ringkasan

Genoz adalah aplikasi pengurang beban modular untuk macOS yang ditulis dalam Rust dan ditargetkan ke MacBook Air M1 8GB. Daemon membaca telemetri OS, menjalankan kebijakan deterministik di `genoz-cortex`, lalu membatasi prioritas/CPU proses background milik user login serta menghentikan service database lokal yang tidak dipakai. Semua aksi berada di user-space, dibatasi pada proses milik user login, dan dapat dipulihkan.

## Masalah

- MacBook Air M1 8GB menjalankan Spotlight indexing (`mdworker_shared`) yang pada audit baseline memakai 1.1–1.8 core secara kontinu dengan 12–17 instance.
- Tekanan memori muncul sebagai churn memory compressor sekitar 160MB/s compress dan 130MB/s decompress pada window sampel, sementara swap used relatif datar sekitar 1.04GB dan swapouts 0.
- Peristiwa thermal pressure tercatat di log `corebrightnessd` pada 2026-12-23, walaupun `pmset -g therm` tidak menunjukkan warning saat diperiksa.
- Browser Microsoft Edge berjalan dengan sekitar 23 proses dan total RSS 1.6–1.9GB; service database lokal `postgresql@15`, `mariadb`, dan `redis` juga berjalan.
- Kontrol manual lewat Activity Monitor tidak deterministik, tidak memiliki hysteresis, dan berisiko menyentuh proses sistem atau proses milik UID lain.

## Tujuan

1. Membatasi CPU proses background milik user login dengan `setpriority` dan duty cycle `SIGSTOP`/`SIGCONT` yang terukur.
2. Menyediakan pembungkus perintah dengan prioritas rendah dan disk I/O throttle tanpa shell.
3. Bereaksi terhadap level memori dan thermal pressure secara deterministik, termasuk hysteresis thermal.
4. Menghentikan service database Homebrew milik user yang sedang tidak dipakai, tanpa `sudo`.
5. Mengaudit proses Microsoft Edge dan memberi prioritas rendah pada renderer milik user saat RSS atau thermal melewati ambang.
6. Menjaga semua aksi aman, reversibel, dan tidak pernah menyentuh proses UID lain atau proses root/sistem.

## Non-goals

- Tidak menambahkan scheduler kernel, hook `vm_compressor`, atau modul kernel yang menegakkan kebijakan.
- Tidak melakukan kill atau `SIGSTOP` pada proses browser.
- Tidak memaksa browser membuang tab background dari RAM; tab discard memerlukan extension atau CDP dan berada di luar fase ini.
- Tidak menggunakan `sudo` untuk aksi rutin.
- Tidak menjalankan Rattle di mesin ini; Rattle hanya untuk x86-64 Linux dan spesifikasinya disiapkan di `specs/policy/invariants.md`.

## Pengguna

Single power user pada MacBook Air M1 8GB yang menjalankan development tooling, browser, dan service lokal. Pengguna memahami terminal dan ingin beban sistem turun tanpa mematikan aplikasi secara permanen.

## Use case

1. **Background CPU cap**
   - `genoz daemon` memilih proses background milik user login yang namanya ada di `background.names`.
   - Proses terpilih mendapat nice `background.nice` (15).
   - Hanya `mdworker_shared` yang masuk `duty_cycle_names` yang mendapat duty cycle; total CPU background dihitung dari `sum(cpu_pct)/100`, lalu duty dihitung terhadap `max_bg_cores` atau `serious_bg_core_cap`.
   - Proses yang sebelumnya dikelola tetapi tidak lagi terpilih dipulihkan dengan `SIGCONT`.

2. **Priority control**
   - `genoz run-cmd -- <program> [args...]` menjalankan program langsung tanpa shell.
   - Proses wrapper mendapat `nice=10` dan `setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_PROCESS, IOPOL_THROTTLE)`.

3. **Memory pressure response**
   - `genoz-mist` mengklasifikasikan memori sebagai Normal/Warn/Critical dan menghitung rate pageins/pageouts/compressions/decompressions per detik.
   - Pada Warn, duty cycle dibatasi maksimum 40; pada Critical, dibatasi maksimum 25.

4. **Thermal response**
   - `genoz-pulse` membaca thermal state macOS: 0 Nominal, 1 Fair, 2 Serious, 3 Critical.
   - `genoz-ember` menahan state Serious selama `exit_hysteresis_s` (60 detik) sebelum turun.
   - Pada effective thermal >= Serious, cap background turun ke `serious_bg_core_cap` (0.5 core).

5. **Unused database service shutdown**
   - `genoz quench` menghentikan service Homebrew milik user yang terdaftar di `services.stop` (default `mariadb`, `postgresql@15`, `redis`) lewat `brew services stop`.
   - Status dilaporkan dari `brew services list`; rollback dilakukan dengan `brew services start mariadb postgresql@15 redis`.

6. **Browser audit dan priority layer**
   - `genoz lens [--seconds N] [--json]` mengaudit proses Microsoft Edge: klasifikasi browser/renderer/gpu/utility/crashpad/other, jumlah, RSS MB, avg CPU%, dan top 10.
   - `genoz-veil` menaikkan nice renderer milik user menjadi 10 jika total RSS renderer Edge >= 1500MB atau thermal >= Serious; jika tidak, memanggil `RestoreNice`. Veil tidak pernah kill atau `SIGSTOP` browser.

## Success metrics

- Tidak ada signal yang dikirim ke proses dengan UID selain UID login; target pelanggaran 0.
- Semua transisi duty cycle dan restore memakai `SIGCONT` dan dapat diverifikasi di log stderr.
- Duty cycle yang diterapkan selalu berada pada rentang 20–100 dan mengikuti cap thermal/memori.
- Hysteresis thermal menahan penurunan dari Serious minimal selama `exit_hysteresis_s`.
- `genoz lens` melaporkan klasifikasi, jumlah, RSS, CPU, dan top 10 proses Edge.
- `genoz quench` menghentikan service sesuai konfigurasi dan melaporkan status dari `brew services list`.
- `genoz --version` melaporkan `0.1.0`; daemon menolak UID 0 dengan exit code 2.
- Konfigurasi default dibuat di `~/.config/genoz/config.toml` bila belum ada.

## Constraints

- Target perangkat: MacBook Air M1 8GB; disk baseline 97% terpakai (7.5–7.9GB bebas dari 229GB).
- Tidak ada third-party kext untuk enforcement; modul kernel hanya probe/load proof.
- Status keamanan mesin: SIP disabled, `kern.securelevel=0`, authenticated-root enabled; tidak ada signing identity.
- Tidak ada XNU patch pada fase ini; `xnu-13432` belum publik dan custom XNU memerlukan Permissive Security.
- Rattle tidak dijalankan di mesin ini karena hanya mendukung x86-64 Linux dan mesin tidak memenuhi kebutuhan RAM/disk build.
- Aktivitas `genoz` dibatasi pada proses milik user login; proses root/sistem hanya diobservasi dan tidak pernah menjadi target aksi.
- Batasan browser: pengurangan RSS lewat tab discard tidak dapat dipaksa dari user-space dan tidak dilakukan pada fase ini.
