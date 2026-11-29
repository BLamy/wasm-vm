---
id: E4-T40c5
epic: 4
title: Page units keep registers, translations and bookkeeping in locals for the whole call
priority: 0.3876925
status: verified
depends_on: [E4-T40c3]
estimate: S
risk: high
capstone: false
---

## Boundary

`crates/jit-translate/src/page_unit.rs` (the unit's external contract, `wasm_vm_core::turbo_jit`, is
unchanged), and the turbo loop's per-call work in `crates/core/src/turbo_units.rs` / `turbo.rs`: a lookup returns
only the unit's handle (the block a bail or code write names is fetched then), and each call compares a small
layout key (RAM, the dirty bitmap, code-write tracking) instead of computing the whole layout. Within one call nothing a unit runs can change the fast TLB, the PMP revision, the code filter or
clear a dirty bit, so the unit loads the registers it uses at entry and stores the written ones at one shared
exit; accumulates TLB hits in a local; caches, for loads and for stores, the last page translated (a probe is a
call to one shared function per module); checks the page's fetch entry once; and skips re-marking the last dirty
page and re-testing the last frame the code filter cleared. Every exit branches to the shared tail.

## Deterministic acceptance

The E4-T40c2 differential suite (`cargo test -p wasm-vm-jit-translate --test page_unit --release`) and the
E4-T40c3 integration suites (`cargo test -p wasm-vm-jit-runtime --release --test page_units
--test e4_t40c3_verifier_invalidation --test e4_t40c3_verifier_sink_gate`) pass; the warm-desktop
`UNITS=256 tools/perf/turbo-equivalence.sh` stays EQUIVALENT; code size per compiled op is reported (the recorded
block set: 178 bytes/op before).

## Verification log

### 2026-11-29 — worker — implemented (claim)

Commit `3047e3749` (the change); head `a0801c60c` (a rustfmt-only commit to E4-T40c4's browser host on top).
Release CLI built after the head (`evidence/e4-t40c5/turbo-equivalence-units.log` records head and binary time).

- `UNITS=256 IMAGE=target/e5-t46/image-sway2/replay-desktop.ext4 bash tools/perf/turbo-equivalence.sh 2000000000`
  — EQUIVALENT: ordinary, turbo and units runs all `trace retired=1999791837`, `state sha256=13965c3c…63db63`;
  units retired 81.3 %.
- `evidence/e4-t40c5/tests.log` — `cargo test -p wasm-vm-jit-translate --release` (incl. the E4-T40c2 differential
  suite, 12 tests with the new `unit_code_size_on_the_recorded_block_set`), `cargo test -p wasm-vm-jit-runtime
  --release` (incl. page_units, e4_t40c3_verifier_invalidation, e4_t40c3_verifier_sink_gate): 46 suites ok;
  `make test-riscv` exit 0. fmt and clippy (core --lib, jit-translate/jit-runtime --all-targets, cli --bins, wasm on
  wasm32) clean.
- Code size on the recorded block set (compiled C, its four code pages): 92.6 bytes per compiled op (178 before).

What changed: see the Boundary. Every exit is now `exit_pc`/`exit_code` + `br` to the shared tail (registers in the
written set, `tlb.hits += hits`, `pc`), so a bail leaves registers exactly as before the op (locals hold the
state after ops `0..op`). The probe is a module function `(vpn, ctx, pmp_rev, kind) -> (ok, ram_add, arch)` that
also requires the entry's page to lie wholly in RAM (a fast entry only ever covers a RAM page); per access, the
cached page's offset and hit flag. Browser effect (E4-T40c4's measurement, same bundle): clicks with units went from
482–3,258 ms to 355–957 ms — still slower than the interpreter until E4-T40c6.

### 2026-11-29 — verifier — VERDICT: refuted

Fresh session; did not write the code. Diff `git show 3047e3749 -- crates` (web/dist and E4-T40c4's 24f7e59bd /
a0801c60c ignored; head 36b12e34a has no further crates/core or crates/jit-translate change). Host rr waived
(2026-09-01). Evidence: `evidence/e4-t40c5/verifier/`.

- P1 LayoutKey covers every layout field that can move — FAILED. The Boundary claims every address outside the key
  (RAM buffer, dirty bitmap, code-write tracking) "is fixed for the machine's life". Predicted false: `xregs`, `pc`,
  `tlb.pmp_rev`, `tlb.hits` and `tlb.slot_stamp` are addresses INSIDE the `Machine` value (`Hart` is inline in
  `Machine`, `lib.rs:314`; `slot_stamp`/`pmp_rev` inline in the TLB, `tlb.rs:180`; only `fast.entries` and the
  exit cell are boxed), so a safe move of the machine changes them while the key stays equal. Observed: promoted
  `crates/jit-runtime/tests/e4_t40c5_verifier.rs::a_machine_moved_mid_run_runs_the_same_with_units` (machine moved
  into a new arena `Box` after 4 calls, then raced against a control) FAILS at the head —
  `e4_t40c5_verifier.rs:67` "moved call 5 (budget 50000) at 0x80013016: PC left 0x80013016 right 0x80013024" —
  and PASSES with the parent's `turbo.rs`/`turbo_units.rs`/`page_unit.rs` (full-layout compare: invalidated=15,
  equal after every call) (`attacks.log` A1). The stale unit reads registers/PMP revision/slot stamps and writes
  registers, PC and the hit count at the machine's OLD address; in the browser (base 0, the Rust heap) that is a
  write into freed heap from safe code. No production caller moves a machine with a host installed today (CLI
  `Box<Machine>`, wasm `RefCell<Inner>`), but the c3 contract the module doc still states (`turbo_units.rs:5-8`:
  "keeps the unit only while ... the machine's TurboLayout are the ones it was compiled for") no longer holds.
  Demand: put the Machine-internal base in the key (e.g. the `xregs` address — one more usize compare; every
  inline field moves with it), or make moving impossible/unsafe by contract; un-ignore the promoted test.
- P2 within-call caches are sound (nothing a unit runs changes the fast TLB, slot stamps, PMP revision, code
  filter or clears a dirty bit) — HELD by reading: units store only into RAM (`probe_function` requires
  `(v<<12)+add <= ram_len-4096`), and the TLB/stamps/filter/bitmaps are host memory outside RAM; filter bits are
  set only by `BlockCache` insert, dirty bits cleared only by a dirty epoch (between calls). Hit counts: one per
  access from the cached `arch`, one per non-first block from `fetch_arch` — the interpreter's `fast_lookup`
  counts (identity stamps uncounted). Sabotage M1 (dirty cache never re-marks): KILLED by 6 page_unit tests
  (`page_unit.rs:620` dirty-bit compare). Sabotage M2 (never re-probe after the first translation of a call):
  SURVIVED every acceptance suite (page_unit 12/12, page_units 4/4, c3 invalidation 4/4, sink gate 1/1) — their
  programs only ever touch pages with one addend. Promoted
  `alternating_pages_with_different_translations_run_the_same_with_units` (identity and alias gigapages, loads and
  stores alternating across three frames in one block) KILLS M2 and passes at the head with units retiring the
  loop (exit_bail 0) (`attacks.log` M1/M2, `promoted-tests-head.log`).
- P3 whole-page-in-RAM probe vs per-access check — HELD. `fast_fill` (`tlb.rs:562-591`) is only called for a page
  the caller proved wholly RAM, so the new failure branch is unreachable for a live entry (the unit never bails
  where it did not); an aligned access inside a whole RAM page passes the interpreter's slice check (never
  proceeds where the interpreter would fault). Fail paths count no hit, so the interpreter's re-probe keeps
  totals equal.
- P4 register state at every exit — HELD. preload = `used` ⊇ `written` (both passes emit identical code; only
  prologue/tail differ), so a register written on one path is written back with its entry value on others; x0 is
  never in either set (`reg`/`set`). Bails are emitted before the op's `set` (probe first in loads/stores), code
  write after the store, boundary after `retire`; BOUNDARY packs `ret | 1<<32 | last` as before. Differential
  suites (`bails_on_ops…`, `verifier_m_extension…x0…`, `self_modifying_stores…`) green.
- P5 branch depths through `$out` and nested ifs — HELD. `ret` = loop depth + 1 (`$out`); every `if` bumps
  `cur_depth_bias` (probe ×2, code filter ×2, branch arms, goto_dynamic); boundary tail `br 1` from inside the loop.
  A wrong in-range depth would diverge in the differential suites; all pass.
- P6 exit block fetched from the slot (`turbo.rs:349-353`) — HELD. Between the call and the fetch nothing touches
  `PageUnits.pages` (the host call does not re-enter the machine; epoch bumps leave slots until the next `find`),
  and the same `block.page_frame` names the slot looked up.
- P7 desktop equivalence at the head — HELD at 300M. `target/release/wasm-vm` rebuilt at 00:18 from 36b12e34a:
  turbo = ordinary fnv `598964cb68d9a1a6`; units `retired=299969291`, `state sha256=9b68d2a1…6ab0cc` equal; share
  80.6 %, code_write=0 (`turbo-equivalence-units-300M.log`). Worker's 2B log: binary 23:38:41 after head a0801c60c
  (23:36:26) — fresh.
- P8 code size reported — HELD: 4 units, 365 ops, 33,806 bytes, 92.6 bytes/op (`code-size.log`).
- COVERAGE: preload/writeback, shared tail, probe cache hit/miss, probe fail branches (tag/stamp/PMP: the TLB-flush
  test), fetch_ok false (`verifier_without_a_fast_fetch_entry…`), dirty and code-filter caches, code-write exit
  (smc tests), LayoutKey mismatch→release (c3 dirty-epoch test), `PageUnits::block` on bail/code write — executed.
  Waived: the probe's RAM-range fail branch (unreachable for a live fast entry, kept as the interpreter's check).
- COLD: worktree at 3047e3749, RUSTFLAGS/CARGO_*/RUST_LOG unset, own target dir: page_unit 12 passed
  (`cold-clone-page-unit.log`); worktree removed.
- SUITE: promoted `crates/jit-runtime/tests/e4_t40c5_verifier.rs` — the alias-page test (passing, kills M2) and the
  machine-move repro (`#[ignore]`d until P1 is fixed; un-ignore it with the fix).

Carry forward unchanged: P2–P8 HELD unless the fix touches `page_unit.rs`. Rerun for the fix: the promoted file
(with `--include-ignored`), the two acceptance suites.

### 2026-11-29 — worker — round 2 (response to P1)

Commit `1974701e2`. `LayoutKey` gains `machine` (the register array's address): the registers, PC and the TLB's
inline stamps, PMP revision and hit counter move with the `Machine` value, so a moved machine no longer matches
any unit's key and the units are dropped. The fast-TLB entry array and the exit cell are boxed (fixed for the
machine's life); the code filter changes only with the block cache (replacement drops every unit). The doc on
`LayoutKey` says so. `page_unit.rs` is unchanged since `3047e3749`, so P2–P8 carry forward.

- The verifier's repro `e4_t40c5_verifier.rs::a_machine_moved_mid_run_runs_the_same_with_units` is no longer
  ignored and passes; `alternating_pages_with_different_translations_run_the_same_with_units` passes.
- At this head (release CLI built after it): `evidence/e4-t40c5/turbo-equivalence-units-round2.log` — EQUIVALENT,
  2 B instructions, units 81.3 %. `evidence/e4-t40c5/tests-round2.log` — jit-translate, jit-runtime (all suites incl.
  e4_t40c5_verifier), `make test-riscv` exit 0; core lib 511 + the wall-clock `gpu_transfer_full_frame_native_budget`,
  which failed once under load and passed three times alone. fmt and clippy clean.

### 2026-11-29 — verifier (round 2) — VERDICT: verified

Fresh session; did not write the code. Incremental scope `git diff 7ccb10d07..1974701e2` (web/dist ignored): only
`crates/core/src/turbo_units.rs` (`LayoutKey.machine` = `self.hart.regs.turbo_jit_addrs().0`, plus the doc) and the
removed `#[ignore]` in `crates/jit-runtime/tests/e4_t40c5_verifier.rs`. `crates/jit-translate/src/page_unit.rs`
unchanged since 3047e3749, so P2–P8 carry forward HELD. Evidence: `evidence/e4-t40c5/verifier-round2/verifier-round2.log`.

- P1 a moved machine drops its units — HELD. Predicted the un-ignored repro passes at the head and fails with the key
  field neutralised. Observed: `e4_t40c5_verifier` 3/3 (moved: invalidated=15, equal after every call); sabotage
  `machine: 0` → `a_machine_moved_mid_run…` FAILS at `e4_t40c5_verifier.rs:67` "moved call 5 (budget 50000) at
  0x80013016: PC" (same divergence as round 1); restored, `git diff crates/core` empty.
- P1b key completeness — HELD by reading. `Machine::turbo_layout` (`turbo_jit.rs:153-186`) bakes in: `xregs`/`pc`
  (inline `[u64;32]`/`u64` in `XRegs`, `hart/regs.rs:25-29`, inline in `Hart` inline in `Machine`, `lib.rs:314`) and
  TLB `slot_stamp`/`pmp_rev`/`hits` (inline, `tlb.rs:180-185`, `tlb.rs:545-547`) — all move with `regs`, so the key's
  `machine` covers them; `ram`/`dirty`/code-write tracking in the key; `fast.entries` is a `Box` built only in
  `FastTlb::new` (`tlb.rs:196`, no reassignment anywhere in core), exit cell a `Box` built only in `Machine::new`
  (`lib.rs:1172`); `code_filter.bits` a fixed-size Vec (`dispatch.rs:515-523`, never resized) whose owner
  `BlockCache` is replaced only in `set_block_cache_capacity` (`lib.rs:1353`), which clears units (`lib.rs:1355`).
  No `self.hart =`/`hart.tlb =`/`*self =` on Machine; snapshot restore restores `Hart` in place (`hart/mod.rs:284`;
  `lib.rs:4678` is validate-only). `base` is fixed per `PageUnits` (`turbo_units.rs:132`).
- P3 exact-head evidence — HELD. `turbo-equivalence-units-round2.log`: "head 1974701e2; binary Nov 29 00:28:09"
  (commit 00:25:23), EQUIVALENT at 2 B, state sha256 13965c3c…db63 equal across turbo/ordinary/units, share 81.3 %.
  `tests-round2.log`: all listed suites ok; the one core failure is the wall-clock
  `gpu_transfer_full_frame_native_budget` (not in this diff), passing alone 3×. Bounded rerun at the clean head:
  page_units 4/4, e4_t40c3_verifier_invalidation 4/4, jit-translate page_unit 12/12.
- P4 novel attack: two live machines swapped in place — HELD. Predicted: `mem::swap` of two boxed unit-running
  machines (different workloads, skewed by 777 instructions) puts each, with its units, at an address where a live
  different machine was; a second swap returns them home. With the key, each must match its identically swapped
  control after every call. Observed: promoted `two_machines_swapped_mid_run_run_the_same_with_units` passes (both
  subjects invalidated=19, units ran before each swap); sabotage `machine: 0` KILLS it ("swap 1 first call 3 …: PC").
- COVERAGE: the new key field executes on every unit call (compile-time key and per-call compare); mismatch→release
  exercised by both move tests. Doc change waived.
- SUITE: promoted `two_machines_swapped_mid_run_run_the_same_with_units` into `crates/jit-runtime/tests/e4_t40c5_verifier.rs`
  (fmt + clippy -D warnings clean).

Commands: `cargo test -p wasm-vm-jit-runtime --release --test e4_t40c5_verifier` (clean + sabotage);
`cargo test -p wasm-vm-jit-runtime --release --test page_units --test e4_t40c3_verifier_invalidation`;
`cargo test -p wasm-vm-jit-translate --test page_unit --release`.
