---
id: E4-T40c9
epic: 4
title: Page units compile AMOs (AMO*.W / AMO*.D) instead of bailing
priority: 0.38769294
status: verified
depends_on: [E4-T40c8]
estimate: S
risk: high
capstone: false
---

## Why

On the warm desktop the page units' largest bail class is atomics (896 K of 2.37 M bails at 300 M
instructions, units at 256): every AMO ends the compiled run and hands control back to the interpreter.
Even fully warm, units lose on clicks (clicks 21–30: 200 ms present with units, 170 ms without), and
bails (6.4 M) outnumber boundary exits (3.9 M). LR/SC stay bails.

## Boundary

`jit_translate::page_unit` compiles `Instr::AmoW` / `Instr::AmoD` (all nine ops, any aq/rl) exactly as
`Hart::execute` performs them on a fast-TLB hit: the access is translated through the store fast entry
(alignment bail, one hit, as `xlate_amo`), the write half counts a second hit (`cstore`), the old value is
loaded, `op(old, x[rs2])` is stored (word ops compare in 32 bits), `rd` gets the old value (sign-extended for
`.W`), and the store marks the dirty page and is tested against the code filter like any store. A unit only
runs with no LR/SC reservation live (existing contract), so the reservation needs no handling.

## Deterministic acceptance

- `cargo test -p wasm-vm-jit-translate --release --test page_unit`: the random differential generator emits
  AMOs (9 ops x W/D x aq/rl) at the data-page bases; all modes match the interpreter. Sabotage: swapping one
  comparison (AMOMIN.W -> gt) must fail `generated_pages_match_the_interpreter_in_every_mode`.
- jit-runtime page-unit suites pass.
- `UNITS=256 tools/perf/turbo-equivalence.sh` and `decoded-cache-equivalence.sh` on the warm desktop at 2 B
  instructions: EQUIVALENT; unit bails fall versus E4-T40c8's 13.0 M.
- Browser: steady-state click comparison, interpreter vs `pages=2048`, 30 clicks each (reported; the default
  stays off until E4-T40c4).

## Adversarial verification

- Hit accounting: an AMO counts two fast-TLB hits in the interpreter; a unit counting one (or three) diverges
  in the arch counters — check `hits` in the differential.
- `rd == rs1` / `rd == rs2` / `rd == x0`: the operands must be read before `rd` is written.
- Word ops: upper half of the stored word is not written; MIN/MAX use signed 32-bit compares, MINU/MAXU
  unsigned 32-bit; result sign-extended into rd.
- AMO to a code page: CODE_WRITE exit after the op with rd already written.
- Misaligned AMO and non-RAM / translation miss: bail before the op, interpreter traps/walks.

## Verification log

### 2026-11-29 — worker — implemented (claim)

Commit `4435f6301` (crates/jit-translate only: `page_unit.rs` +110, `tests/page_unit.rs` +16).

- `evidence/e4-t40c9/page-unit-tests.log` — 12/12 page-unit tests pass; the generator now emits AMOs (20% of
  memory ops: 9 ops x W/D x aq/rl at the data-page bases, all three modes). Sabotage: `(Min, true)` -> `i32_gt_s`
  made `generated_pages_match_the_interpreter_in_every_mode` fail (assert_same, tests/page_unit.rs:650); restored.
- `evidence/e4-t40c9/turbo-equivalence-units.log` — warm desktop, 2 B instructions, units 256: turbo, ordinary
  and units EQUIVALENT (`trace fnv64=45559d4d1d274649`, state sha256 `558c3f8d…f0cc18`, identical to E4-T40c8).
  Unit calls 41.2 M (44.8 M before), bails 8.25 M (13.0 M), share 77.7%; turbo slow ops 18.9 M (24.7 M).
- `evidence/e4-t40c9/decoded-cache-equivalence-units.log` — EQUIVALENT at 4096 / 16384 / 262144, CACHE-INDEPENDENT.
- `evidence/e4-t40c9/tests.log` — jit-runtime suites and the core turbo suite (100) pass. fmt and clippy clean.
- Browser (bundle built from this tree, `evidence/e4-t40c9/browser-steady-*.{json,log}`, 30 clicks each):
  interpreter present median 171.6 ms (clicks 21–30: 170.8); `pages=2048` 204.6 ms (21–30: 189.3, was 200 at
  E4-T40c8), unit bails 5.41 M (6.4 M). Units still lose on clicks; the default stays off (E4-T40c4/E4-T40c7).

Demonstrates: AMOs execute inside units with interpreter-identical architectural state, hit counts and memory
on the warm desktop and in the random differential, and cut unit bails by 37%.

### 2026-11-29 — verifier — VERDICT: verified

Fresh session; diff `git show 4435f6301 -- crates` read against `Hart::execute` AmoW/AmoD
(crates/core/src/hart/mod.rs:1945-1977), `xlate_amo` (:586), `camoload32/64` (:861-869), `checked_store`
/`fast_data` (:745, :798), `amo_w`/`amo_d` (:173, :214) and the unit-run guards (turbo.rs:293,
turbo_jit.rs:212). Predictions written before running anything:

- P1 hit accounting — HELD. Predicted: interpreter counts exactly two fast-TLB hits per AMO hit
  (`xlate_amo` -> `fast_hit`, then `cstore` -> `fast_data` -> `fast_hit`, same FAST_STORE entry and
  `ctx & STORE_CTX_MASK`); the emitter counts `probe(KIND_STORE)` + `tc[1].arch` = two. Observed: the
  new directed test passes TLB-hit equality in Supervisor/SupervisorAlias; sabotage removing the second
  hit fails it at `AMO corners Supervisor call 3 ... TLB hits` (tests/page_unit.rs:626,
  `evidence/e4-t40c9/verifier/sabotage-one-hit.log`).
- P2 operand order (rd==rs1, rd==rs2, rd==x0, rd==rs1==rs2) — HELD. Predicted: rs1 is consumed into
  local `a` by `probe`, rs2 into `rhs` before `set(rd)`, and `set` emits nothing for x0. Observed: directed
  `amoadd.w x4,x4,(x23)`, `amoswap.d x5,x2,(x5)`, `amomaxu.w x0,x2,(x6)`, `amoor.d x7,x7,(x7)` match an
  independent Rust reference (memory and rd) for 121 operand pairs in all three modes.
- P3 word semantics — HELD. Predicted: `.W` stores only the low 32 bits (`i64_store32`), MIN/MAX use
  `i32_lt_s/gt_s`, MINU/MAXU `i32_lt_u/gt_u` on wrapped operands, rd = sext32(old). Observed: all 9 ops x
  W/D over 11 sign-boundary values (0, 1, -1, i32::MIN sext, 0x8000_0000, 0x7FFF_FFFF, 0xFFFF_FFFF,
  i64::MIN/MAX, 0x1_7FFF_FFFF, 0xFFFF_FFFF_0000_0001) match the reference, upper word preserved.
  Sabotage `(Minu, true) -> i32_lt_s` fails the directed test (tests/page_unit.rs:650,
  `evidence/e4-t40c9/verifier/sabotage-minu-w-signed.log`).
- P4 code-page AMO — HELD. Predicted: `set(rd)` precedes `after_store`, so the CODE_WRITE exit leaves rd
  written and retired count includes the AMO. Observed: 110 code-write exits / 110 page flushes per mode
  (the other 11 iterations were first-touch bails whose remainder the interpreter ran), registers and RAM
  equal after every exit.
- P5 misaligned AMO and store-entry miss — HELD. Predicted: misaligned bails before the op (interpreter
  raises StoreAddrMisaligned, mcause 6); a page with only a load fast entry bails on the store probe.
  Observed: `verifier_amo_store_entry_miss_and_misaligned_bail` — 33 bail exits per mode (16 load misses,
  16 store-entry misses, 1 misaligned), both machines at TRAP with mcause 6.
- P6 reservation — HELD (by inspection). `turbo_unit` returns NotRun when `hart.resv.is_some()`
  (turbo.rs:293), `turbo_unit_inputs` likewise (turbo_jit.rs:212); LR/SC stay uncompiled, so no
  reservation can arise inside a call (chains included). Units run only under `UnitCaptures`, so the
  skipped `capture.store` is not observable.
- P7 warm-desktop equivalence — HELD. Re-ran `UNITS=256 bash tools/perf/turbo-equivalence.sh 2000000000
  target/e4-t40c9/verifier-teq` with a release CLI built at d1f5d69a4: EQUIVALENT, turbo/ordinary
  `fnv64=45559d4d1d274649`, all three `state sha256=558c3f8d…f0cc18`, units bail=8251498, calls 41210988 —
  identical to the worker's log (`evidence/e4-t40c9/verifier/turbo-equivalence-units.log`).
- COVERAGE — every changed emitter line executed: all 18 op x width encodings run compiled inside units
  (directed test: < 40 bails per mode, so no AMO variant bails), the bail paths and code-write exit are
  exercised. Note: the random generator's rd/base sets are disjoint, so it never produced rd==rs1; the
  directed test closes that.
- SUITE: promoted `verifier_amo_corners_aliasing_and_code_page_writes` and
  `verifier_amo_store_entry_miss_and_misaligned_bail` (crates/jit-translate/tests/page_unit.rs); full
  page_unit suite 14/14 (`evidence/e4-t40c9/verifier/page-unit-tests.log`). Sabotages restored;
  `git diff crates/jit-translate/src` empty.

Commands: `cargo test -p wasm-vm-jit-translate --release --test page_unit`; `cargo clippy -p
wasm-vm-jit-translate --release --tests -- -D warnings`; `cargo build --release -p wasm-vm-cli`; the
turbo-equivalence command above.
