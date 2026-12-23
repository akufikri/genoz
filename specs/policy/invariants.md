# Policy Invariants — Genoz

Enam invariant berikut adalah kontrak kebijakan Genoz yang harus dipenuhi implementasi user-space dan disiapkan untuk diport ke spec Rattle pada host x86-64 Linux. Status verifikasi formal: belum dijalankan.

## INV-01 — Proses UID lain tidak pernah di-SIGSTOP

```yaml
id: INV-01
name: other_uid_never_sigstop
statement: >
  forall p: Process, t: Time.
    uid(p, t) != login_uid(t)
    implies not sigstop(p, t)
```

Rationale: proses milik UID lain, termasuk proses root/sistem, berada di luar batas aksi Genoz. `SIGSTOP` lintas UID melanggar batas keamanan dan tidak boleh terjadi walaupun seleksi nama cocok.

## INV-02 — Duty cycle hanya untuk mdworker_shared

```yaml
id: INV-02
name: duty_cycle_only_mdworker_shared
statement: >
  forall p: Process, t: Time.
    duty_cycle_active(p, t)
    implies (uid(p, t) == login_uid(t) and name(p, t) == "mdworker_shared")
```

Rationale: `SIGSTOP`/`SIGCONT` hanya boleh dikenakan pada `mdworker_shared` milik user login; proses background lain hanya boleh mendapat nice. Konfigurasi default `duty_cycle_names = ["mdworker_shared"]` dan tidak ada nama lain yang boleh masuk duty cycle pada fase ini.

## INV-03 — Duty cycle berada pada rentang 20–100

```yaml
id: INV-03
name: duty_bounds
statement: >
  forall p: Process, t: Time.
    duty_cycle_active(p, t)
    implies (20 <= duty_pct(p, t) and duty_pct(p, t) <= 100)
```

Rationale: nilai duty dihitung dari rasio `cap_cores / bg_cores * 100`, dibulatkan ke bawah, lalu di-clamp ke `[20, 100]`; `100` dipakai bila `bg_cores <= cap_cores`. Batas bawah mencegah proses tidak pernah dijalankan, batas atas mencegah nilai di luar persentase.

## INV-04 — Thermal Serious cap maksimum 0.5 core

```yaml
id: INV-04
name: serious_thermal_core_cap
statement: >
  forall t: Time.
    effective_thermal(t) >= Serious
    implies cap_cores(t) <= 0.5
```

Rationale: saat effective thermal mencapai Serious atau lebih, `serious_bg_core_cap` (default 0.5) menggantikan `max_bg_cores` (1.0). Effective thermal memakai hysteresis `genoz-ember` dengan `exit_hysteresis_s = 60` agar keputusan tidak berosilasi.

## INV-05 — Memory Critical membatasi duty maksimum 25

```yaml
id: INV-05
name: critical_memory_duty_cap
statement: >
  forall p: Process, t: Time.
    (memory_level(t) == Critical and duty_cycle_active(p, t))
    implies duty_pct(p, t) <= 25
```

Rationale: level memori Critical adalah kondisi paling ketat; duty cycle dibatasi maksimum 25. Level Warn dibatasi maksimum 40. Klasifikasi berasal dari `genoz-mist`.

## INV-06 — Restore selalu mengirim SIGCONT

```yaml
id: INV-06
name: restore_always_sigcont
statement: >
  forall p: Process, t: Time.
    restore(p, t)
    implies sigcont_sent(p, t)
```

Rationale: setiap restore, termasuk `RestoreDuty` saat PID tidak lagi terpilih dan `restore_all` saat daemon exit atau menerima Ctrl-C, harus mengirim `SIGCONT`. Ini mencegah proses tetap tertahan dalam keadaan `SIGSTOP`.
