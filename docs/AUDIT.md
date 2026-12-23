# Audit Baseline — Genoz

Audit ini mencatat kondisi baseline sebelum intervensi Genoz. Temuan observasi dipisahkan dari hipotesis kausal. Tidak ada klaim bahwa salah satu temuan telah terbukti menjadi penyebab panas.

## Ringkasan bukti

| Temuan | Bukti terukur | Status | Implikasi |
|---|---|---|---|
| Aktivitas `mdworker_shared` | 12–17 proses `mdworker_shared`; total 1.1–1.8 core secara kontinu pada window sampling. | Terbukti (observasi) | Kandidat utama duty cycle; tanpa bukti kausal terhadap panas. |
| Memory compressor churn | Sekitar 160MB/s compress dan 130MB/s decompress; swap used datar sekitar 1.04GB; swapouts 0 pada window sampel. | Terbukti (observasi) | Beban compressor nyata meski swap tidak bertambah pada window tersebut. |
| Peristiwa thermal pressure | Log `corebrightnessd` pada 2026-12-23 mencatat level 2 pada 14:36→14:37, holders sampai 14:52; DarkWake level-1 blips pada 12:22 dan 12:47. | Terbukti (log) | Ada peristiwa pressure yang tercatat; penyebabnya belum ditentukan. |
| `pmset -g therm` | Tidak menunjukkan warning saat diperiksa. | Terbukti (observasi saat query) | Tidak membatalkan log `corebrightnessd`; ini sinyal dan waktu pengamatan yang berbeda. |
| Kapasitas disk | 97% terpakai; 7.5–7.9GB bebas dari 229GB. | Terbukti (observasi) | Ruang build/test terbatas; Rattle tidak dapat di-build di mesin ini. |
| Spotlight indexing | Spotlight indexing aktif pada `/System/Volumes/Data`. | Terbukti (observasi) | Konteks munculnya `mdworker_shared`; bukan bukti kausal panas. |
| Proses Microsoft Edge | Sekitar 23 proses; total RSS sekitar 1.6–1.9GB. | Terbukti (observasi) | Kandidat layer nice renderer; bukan bukti bahwa Edge menyebabkan pressure. |
| Service database lokal | `postgresql@15`, `mariadb`, dan `redis` berjalan. | Terbukti (observasi) | Kandidat `genoz quench`; pemakaian aktual per service tidak diklaim di sini. |
| Penyebab panas | Kombinasi `mdworker_shared` 1.1–1.8 core, compressor churn, Edge RSS, dan service DB disebut sebagai kandidat kontributor. | Hipotesis | Belum diuji dengan eksperimen terkontrol; tidak boleh disebut proven. |
| Efektivitas intervensi Genoz | Penurunan beban/suhu setelah duty cycle, nice, atau stop service. | Hipotesis | Perlu pengukuran sebelum/sesudah; belum ada hasil intervensi pada dokumen ini. |

## Catatan interpretasi

- Angka `mdworker_shared`, compressor, swap, disk, Edge, dan service database adalah hasil observasi baseline, bukan hasil setelah Genoz dijalankan.
- `pmset -g therm` tanpa warning dan catatan `corebrightnessd` tidak saling menghapus; keduanya dicatat sebagai bukti pada waktu/metode berbeda.
- Hubungan antara pressure event, pemakaian CPU background, memory compressor, RSS Edge, dan suhu permukaan belum ditetapkan. Dokumen ini tidak menyatakan cause yang sudah terbukti.
- Audit browser hanya mencakup klasifikasi proses, jumlah, RSS, dan CPU. Tab discard background memerlukan extension atau CDP dan tidak dilakukan pada fase ini; user-space tidak dapat memaksa browser membuang tab dari RAM.
- Service database yang berjalan belum tentu tidak dipakai; `genoz quench` adalah aksi eksplisit yang perlu rollback `brew services start mariadb postgresql@15 redis` bila service dibutuhkan kembali.
