# RATTLE — Rencana Verifikasi

## Status

Rattle belum dijalankan di mesin ini. Rattle hanya mendukung x86-64 Linux (dengan AVX2), tidak memiliki binary siap pakai, dan build compiler-nya membutuhkan sekitar 16–32GB RAM serta disk besar dengan waktu 4–6 jam pada 12 core. Mesin ini MacBook Air M1 8GB (arm64) dengan disk 97% terpakai dan hanya sekitar 7.9GB bebas, sehingga tidak memenuhi syarat build.

## Apa yang akan ditegakkan Rattle

Rattle adalah bahasa dependently-typed bergaya Rust yang memverifikasi program sampai byte executable x86-64 Linux. Dalam proyek ini, Rattle direncanakan untuk memverifikasi kontrak kebijakan scheduler yang bersifat statis, bukan untuk menjadi runtime enforcement di macOS.

Invariant yang akan diport ke spec Rattle ada di `specs/policy/invariants.md`:

- proses UID lain tidak pernah menerima `SIGSTOP`;
- duty cycle hanya berlaku untuk `mdworker_shared`;
- duty cycle berada pada rentang 20–100;
- thermal Serious menghasilkan cap kebijakan maksimum 0.5 core;
- memory Critical membatasi duty maksimum 25;
- restore selalu mengirim `SIGCONT`.

Dengan Rattle, kontrak `requires`/`ensures` dapat membuktikan bahwa fungsi keputusan dan aksi pada implementasi yang diport tidak melanggar invariant tersebut. Ini adalah bukti formal atas program/spesifikasi, bukan penegakan kebijakan pada kernel macOS.

## Mengapa user-space-only di macOS

- Rattle hanya menargetkan x86-64 Linux; tidak ada target macOS Apple Silicon.
- Kext publik tidak dapat menghook scheduler atau `vm_compressor`; XNU patch memerlukan custom kernel, Permissive Security, dan source yang belum tersedia (`xnu-13432` belum publik).
- Karena itu, Genoz menegakkan kebijakan di user-space macOS dan menyimpan kontrak portabel untuk diverifikasi terpisah saat host x86-64 Linux tersedia.

## Planned bootstrap commands

Jalankan di host x86-64 Linux dengan AVX2 dan resource yang memadai.

Pemeriksaan prasyarat:

```bash
uname -sm
grep -m1 -o avx2 /proc/cpuinfo
nproc
free -g
df -h .
bash --version | head -1
ls --version | head -1
gcc --version | head -1
bazel --version
rustup --version
```

Bootstrap compiler:

```bash
git clone https://github.com/anthropics/rattle.git
cd rattle/rattle
(cd ../antt && rustup target add x86_64-unknown-linux-musl)
./bootstrap.sh
```

Hasil yang diharapkan adalah `build/rattle`. Bootstrap yang sehat dapat tidak mencetak output selama sekitar satu jam dan total build dapat memakan 4–6 jam pada 12 core dengan 32GB RAM. Test suite Rattle direkomendasikan pada mesin dengan 32GB RAM dan 100GB disk.

## Rencana porting spec

1. Gunakan `specs/policy/invariants.md` sebagai sumber kontrak yang portabel.
2. Port tiap invariant menjadi `requires`/`ensures` atau spesifikasi formal Rattle untuk fungsi seleksi proses, perhitungan duty, cap thermal/memori, dan restore.
3. Jalankan bukti Rattle di host x86-64 Linux setelah host tersedia; jangan mengklaim verifikasi sebelum proof benar-benar diperiksa.
4. Pertahankan implementasi runtime Genoz di Rust user-space macOS; Rattle tidak menggantikan daemon, kext, atau aksi OS.
