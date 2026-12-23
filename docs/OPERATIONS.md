# Operations — Genoz

## Konfigurasi

Path konfigurasi default:

```text
~/.config/genoz/config.toml
```

Jika file belum ada, Genoz menulis konfigurasi default. Isi lengkap dan arti setiap field ada di `docs/TRD.md`.

## Perintah

### Daemon

```bash
genoz daemon
genoz daemon --config ~/.config/genoz/config.toml --poll-ms 500
genoz daemon --once
genoz daemon --dry-run
genoz daemon --simulate-thermal serious
```

- `--config PATH`: memakai file konfigurasi tertentu.
- `--poll-ms N`: override interval sampling.
- `--dry-run`: probe dan policy tetap berjalan, tetapi aksi tidak dieksekusi.
- `--once`: satu siklus lalu keluar.
- `--simulate-thermal nominal|fair|serious|critical`: mengganti input thermal untuk pengujian hysteresis dan cap.

Daemon harus dijalankan sebagai user login. Jika dijalankan sebagai root, proses keluar dengan exit code `2` dan pesan:

```text
genoz: run as login user, not root
```

Saat daemon berhenti normal atau menerima Ctrl-C, `restore_all` mengirim `SIGCONT` ke proses yang dikelola.

### Doctor

```bash
genoz doctor
```

Memeriksa kondisi runtime dan konfigurasi. Jalankan setelah perubahan konfigurasi atau sebelum menjalankan daemon.

### Audit browser

```bash
genoz lens
genoz lens --seconds 5
genoz lens --seconds 5 --json
```

Mengaudit Microsoft Edge: klasifikasi proses (browser/renderer/gpu/utility/crashpad/other), jumlah proses, RSS MB, avg CPU%, dan top 10. `--json` menghasilkan output JSON.

### Quench service database

```bash
genoz quench
```

Menghentikan service Homebrew milik user yang terdaftar di `services.stop` (default `mariadb`, `postgresql@15`, `redis`) dengan `brew services stop`, lalu melaporkan status dari `brew services list`. Tidak memakai `sudo`.

Rollback:

```bash
brew services start mariadb postgresql@15 redis
```

### Wrapper command

```bash
genoz run-cmd -- <program> [args...]
```

Contoh:

```bash
genoz run-cmd -- rsync -a src/ backup/
```

Program dijalankan langsung tanpa shell, dengan nice 10 dan `setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_PROCESS, IOPOL_THROTTLE)`.

### Versi

```bash
genoz --version
```

Output yang diharapkan:

```text
0.1.0
```

## Log dan observability

Transisi state daemon ditulis ke stderr. Log mencakup perubahan yang dapat direkonstruksi:

- seleksi proses background milik user dan pemberian nice;
- perubahan duty cycle (`SIGSTOP`/`SIGCONT`) beserta nilai duty;
- `RestoreDuty` saat PID yang dikelola tidak lagi terpilih;
- transisi thermal (termasuk hysteresis) dan memory level;
- perubahan nice renderer oleh veil;
- stop service oleh quench dan status `brew services list`.

Contoh bentuk pesan:

```text
tempo: pid=1234 name=mdworker_shared duty=50
tempo: pid=1234 restore SIGCONT
veil: renderer nice=10 total_rss_mb=1840
quench: stop mariadb
```

`--json` pada `genoz lens` mengirim JSON ke stdout; log transisi tetap ke stderr. `--dry-run` tetap mencatat keputusan tanpa mengeksekusi aksi.

## Rollback dan uninstall

### Pulihkan service

```bash
brew services start mariadb postgresql@15 redis
```

### Uninstall

1. Unload kext jika pernah dimuat:

```bash
sudo kmutil unload -b com.genoz.aegis
```

2. Hapus konfigurasi:

```bash
rm -rf ~/.config/genoz
```

3. Hapus binary:

```bash
rm -f "$(command -v genoz)"
```

4. Hapus build artifact:

```bash
rm -rf target kernel/aegis/build/GenozAegis.kext kernel/aegis/build
```

5. Pastikan service database sudah dipulihkan bila perlu:

```bash
brew services start mariadb postgresql@15 redis
```
