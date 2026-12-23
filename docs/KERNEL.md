# KERNEL — Genoz Aegis

## Tujuan dan batas

`GenozAegis` (`com.genoz.aegis`) adalah kext probe/load proof. Tujuannya hanya membuktikan jalur build, load, dan telemetry kernel di mesin ini: saat start, kext menetapkan IORegistry property `genoz_version = "0.1.0"` dan menulis IOLog saat start/stop.

Kext ini **tidak** memiliki hook scheduler, **tidak** memiliki hook `vm_compressor`, dan bukan lapisan enforcement. Semua pembatasan CPU, prioritas, memori, thermal, dan service tetap dilakukan di user-space.

Bundle build berada di:

```text
kernel/aegis/build/GenozAegis.kext
```

## Public kext API vs XNU patch

Public kext API tidak menyediakan hook untuk mengubah kebijakan scheduler atau `vm_compressor`. Mengubah kebijakan tersebut memerlukan patch XNU/custom kernel, yang membutuhkan Permissive Security dan source XNU yang sesuai. Source `xnu-13432` belum publik; tag terbaru yang terlihat adalah `xnu-12377`. Karena itu, fase ini tidak melakukan patch XNU dan hanya menjalankan probe/load proof.

## Status security policy

| Item | Status |
|---|---|
| SIP | disabled |
| `kern.securelevel` | `0` |
| authenticated-root | enabled |
| KDK/Xcode full | tidak tersedia |
| `clang -fapple-kext` | tersedia |
| signing identity | tidak ada |
| Third-party kext di Apple Silicon | memerlukan AuxKC + reboot; jalur kernel tidak resmi memerlukan Permissive Security |

Tanpa signing identity, kext ini hanya untuk bukti lokal dan bukan artefak distribusi.

## Target arsitektur dan kontrak binary

Kernel mesin adalah `RELEASE_ARM64_T8103 arm64e` dengan `hw.cpusubtype = 2`; kernel berada di `/System/Library/Kernels/kernel.release.t8103` dan `kmutil` juga `arm64e`. Karena itu kext Apple Silicon harus dibangun untuk `arm64e`, bukan `arm64` ALL.

Build memakai target `arm64e`:

```text
clang -arch arm64e -mkernel -fapple-kext ...
ld -arch arm64e -kext -o ...
```

`ld` harus dijalankan tanpa `-r`; `-r` menghasilkan `MH_OBJECT` dan kext akan ditolak.

Binary kext wajib memiliki `_kmod_info`. Tambahkan:

```c
#include <mach/kmod.h>
KMOD_EXPLICIT_DECL(com.genoz.aegis, "0.1.0", 0, 0)
```

Verifikasi simbol dengan `nm` harus menunjukkan `_kmod_info`.

`Info.plist` wajib memuat `OSBundleLibraries` untuk:

- `com.apple.kpi.bsd` = `9.0.0`
- `com.apple.kpi.iokit` = `9.0.0`
- `com.apple.kpi.libkern` = `9.0.0`
- `com.apple.kpi.mach` = `9.0.0`

Library tersebut diperlukan agar resolver `kmutil` dapat me-resolve `IOService::gMetaClass`.

## Build

```bash
bash kernel/aegis/build.sh
```

Hasil build adalah bundle `kernel/aegis/build/GenozAegis.kext`.

## Diagnostik dan load gate

`kextutil -n -v` tidak didukung di macOS ini (`-n is not a supported kmutil mode`). Gunakan diagnostik `kmutil` dengan path absolut:

```bash
cd kernel/aegis
kmutil print-diagnostics --bundle-path "$PWD/build/GenozAegis.kext"
```

Ownership bundle harus `root:wheel` (misalnya `sudo chown -R root:wheel kernel/aegis/build/GenozAegis.kext`). Setelah ownership `root:wheel`, diagnostik yang tersisa hanya:

```text
Authenticating extension failed: Bad code signature
Dependencies: OK
```

Tidak ada error arch, ownership, `_kmod_info`, atau symbol.

Load:

```bash
cd kernel/aegis
sudo kmutil load --bundle-path "$PWD/build/GenozAegis.kext" -v
```

Pada kondisi saat ini load berhenti di gate approval dengan pesan:

```text
Extension with identifiers com.genoz.aegis not approved to load. Please approve using System Settings.
```

Exit code: `27`. Karena belum di-approve, `kmutil showloaded` dan `ioreg` belum menampilkan `com.genoz.aegis` atau `genoz_version`.

Langkah berikut:

1. Approve di **System Settings → Privacy & Security → Allow kernel extension**.
2. Reboot bila diminta.
3. Login kembali, lalu ulangi `sudo kmutil load --bundle-path "$PWD/build/GenozAegis.kext" -v`.

## Verifikasi setelah approval

```bash
kmutil showloaded | grep com.genoz.aegis
ioreg -l -w0 | grep -i genoz_version
```

Hasil `genoz_version` harus bernilai `0.1.0`.

## Unload

```bash
sudo kmutil unload -b com.genoz.aegis
```

## Risiko

- Keuntungan kext di luar probe hanya dapat dicapai dengan custom XNU; perubahan kernel dapat menyebabkan panic atau boot failure.
- Approval AuxKC dapat hilang setelah update macOS atau perubahan security policy; kext perlu dimuat ulang.
- Tidak ada signing identity, sehingga bundle tidak layak didistribusikan dan harus dianggap artefak lokal.
- Mengaktifkan Permissive Security atau mengubah boot security menurunkan jaminan keamanan mesin.
- Kext probe tidak boleh dianggap sebagai bukti bahwa enforcement scheduler/compressor bekerja; enforcement fase ini tetap user-space.
