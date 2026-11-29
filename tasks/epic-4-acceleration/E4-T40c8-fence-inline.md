---
id: E4-T40c8
epic: 4
title: FENCE retires inline in the turbo loop and inside page units
priority: 0.38769295
status: verified
depends_on: [E4-T40c6]
estimate: S
risk: high
capstone: false
---

## Why

On the warm desktop (300 M instructions, units at 256), page units bailed 2.37 M times: atomics 896 K, CSR
accesses 620 K, FENCE 444 K. FENCE retires as a no-op in `Hart::execute` (one in-order hart), yet the turbo loop
hands it to the ordinary executor, and as a block terminator that ends the turbo run (back to the run loop) and
ends a unit's call.

## Boundary

`Hart::turbo_step` completes FENCE (not FENCE.I) inline — the PC advances, nothing else changes, exactly as
`execute` — and `jit_translate::page_unit` compiles it as the end of its block (continue at the next address).

## Deterministic acceptance

`tools/perf/turbo-equivalence.sh` (turbo vs ordinary, record-based evidence identical) and with `UNITS=256`, and
`decoded-cache-equivalence.sh`, on the warm desktop at 2 B instructions; the core turbo equivalence suite and
the compiled-tier suites pass; fewer unit bails and turbo exits per instruction.

## Verification log

### 2026-11-29 — worker — implemented (claim)

Commit `a31d44696`. (The release CLI used for the logs was built from the identical tree just before the commit;
the commit added only these files.)

- `evidence/e4-t40c8/turbo-equivalence-units.log` — warm desktop (generation 6 manifest), 2 B instructions:
  turbo and ordinary record-based evidence identical (`trace fnv64=45559d4d1d274649`), units match (state digest
  `558c3f8d…f0cc18`); EQUIVALENT. Turbo entries 9,459,220 (15,868,295 before the change on generation 5's run),
  ops per entry 211.4 (126.0); unit calls 44.8 M (51.0 M), bails 13.0 M (14.7 M).
- `evidence/e4-t40c8/decoded-cache-equivalence-units.log` — EQUIVALENT at 4096 / 16384 / 262144, CACHE-INDEPENDENT.
- `evidence/e4-t40c8/tests-pre.log` — core lib 511 + the wall-clock `gpu_transfer_full_frame_native_budget` (flaky
  under load, unrelated), jit-translate and jit-runtime all pass. fmt and clippy clean.
- Browser (same artifacts; old bundle on 8142 vs new on 8125, interleaved, `evidence/e4-t40c8/*-1.json`, `*-2.json`):
  with units off the change is neutral (click 195–203 vs 197–202 ms, node -e 1.20–1.23 s both); with units on
  (`pages=2048`) node -e 0.98–1.05 s (units help Node) while clicks in the first 8 trials are 337–342 ms (units still
  cost clicks — E4-T40c7).

### 2026-11-29 — verifier — VERDICT: verified

Fresh session; did not write the change. Scope: `git show a31d44696 -- crates` (turbo.rs +7, page_unit.rs +8) and
the claim above. Host rr waived (2026-09-01 policy); evidence is guest-layer record-based equivalence plus
deterministic tests. All runs on HEAD `d36ea3fed` (crates identical to `a31d44696`), release CLI up to date.

- P1 FENCE is a no-op in `Hart::execute` — HELD. Predicted: the `Fence { .. }` arm yields `(0, 0, pc_next)` with
  no CSR/bus/reservation effect and the shared tail does `write(x0, 0)`, `pc = pc_next`, `capture.finish(0, 0)`.
  Observed exactly that (crates/core/src/hart/mod.rs:1982 and the retirement tail ~2680); `integer_result` does not
  claim FENCE; `successful_store` stays `None`, so no reservation change. The inline arm
  (crates/core/src/hart/turbo.rs:189-192) does `pc = pc_next`, `capture.finish(0, 0)` — same rd/value/memory fields
  (no `capture.load/store` call in either). `retire_cached_op` adds only `retire_tick` (= `retire_span(1)`, the
  same sum `settle_retired` applies) and FENCE.I-only cache work, so nothing FENCE-specific is skipped.
- P2 decoder coverage — HELD. Predicted every MISC-MEM funct3=000 word maps to `Instr::Fence` (fm/pred/succ/rd/rs1
  preserved, all ignored by execute) and FENCE.I/SFENCE.VMA never do. Observed crates/core/src/decode.rs:1626-1643:
  funct3=000 → `Fence` (fence.tso, pause, any fm), funct3=001 only `0x0000100F` → `FenceI`; SFENCE.VMA is the
  SYSTEM opcode → `SfenceVma` (decode.rs:744). No compressed form expands to FENCE. The promoted test runs a fence
  with rd=x5/rs1=x6 and asserts x5 is untouched.
- P3 boundary equivalence — HELD. Predicted: FENCE is a block terminator (`dispatch::is_terminator`), so inline
  completion leaves `idx == ops.len()` and the next iteration is the turbo loop's own boundary (horizon, budget,
  fabric/device test, `before_block` time-shadow bookkeeping) — the same path every inline branch/jal already takes;
  the run-loop work the old Slow path reached (interrupt sampling, `boundary_sync`) is a function of mtime alone
  while the fabric is quiescent and FENCE touches no CSR/device. Observed: crates/core/src/turbo.rs:480-500 and
  module docs; record-based evidence below agrees under every slicing.
- P4 core turbo equivalence suite — HELD. `cargo test -p wasm-vm-core --lib --release turbo`: 100 passed
  (`evidence/e4-t40c8/verifier/core-turbo-tests.log`). No existing scenario contained a FENCE (grep), so I promoted
  `turbo_equivalence_tests::fence_variants_retire_inline_between_inline_ops`: fence rw,rw / fence.tso / pause /
  fence-with-rd,rs1 between inline loads and stores, FENCE as the first op of a block (branch target), FENCE as the
  last word of a page (0xFFC, next block on the next page), and FENCEs inside an M-mode CLINT timer handler; div
  0/1/3, all SLICINGS (budgets 1, 2, 3, 5, 97, mixed), traced and untraced, comparing trace hash, hart snapshot,
  CLINT, progress counters, resume point and RAM after every run call; plus stats: slow ops ≤ setup + 4 per
  interrupt and, without a CLINT, turbo entries < fences/4.
- P5 sabotage — HELD (caught). (a) inline FENCE writes rd: promoted test FAILS at the equivalence assert
  (`sabotage-write-rd.log`); the other 99 turbo tests pass — the pre-existing suite was blind to FENCE. (b) inline
  FENCE pc += len+2: FAILS (`sabotage-pc-plus-2.log`). (c) FENCE back to Slow (the pre-change behaviour): FAILS the
  stats assertion, entries 2101 for 2100 fences (`sabotage-revert-to-slow.log`). (d) page_unit FENCE
  `goto_static(next + 4)`: jit-translate `page_unit` FAILS 2 tests (`sabotage-unit-skip-next.log`). All reverted;
  `git diff crates` shows only the promoted test.
- P6 page_unit FENCE arm — HELD. Predicted it equals the not-taken arm of `branch!`: `retire(nops)` with
  `nops == ops.len()` (FENCE is a terminator, so it is the last op and the whole block compiled), then
  `goto_static(off + len)`, which handles an in-page successor, an off-page successor (chain or exit) and a FENCE as
  the only op (prologue(1)). Observed page_unit.rs:984-990 vs 890-910; `cargo test -p wasm-vm-jit-translate --test
  page_unit --release` 12 passed (its `slow` feature emits FENCE `0x0ff0000f`, now compiled, against the
  interpreter), `cargo test -p wasm-vm-jit-runtime --release --test page_units` 4 passed
  (`jit-translate-page-unit.log`, `jit-runtime-page-units.log`).
- P7 warm desktop — HELD. `IMAGE=target/e5-t46/image-sway2/replay-desktop.ext4 bash tools/perf/turbo-equivalence.sh
  300000000 target/c8v`: turbo = ordinary `trace fnv64=5815b9b26407c460`, retired 299,963,056, state
  `bd175a1b…1a536f`, EQUIVALENT (`turbo-equivalence-300M.log`); with `UNITS=256` units match the same digest,
  calls 6.29 M, bails 1.98 M, EQUIVALENT (`turbo-equivalence-300M-units256.log`). Ops per entry 216.5 (worker's 2 B:
  211.4). Worker's 2 B logs (`turbo-equivalence-units.log`, `decoded-cache-equivalence-units.log`) read: EQUIVALENT
  and CACHE-INDEPENDENT, figures as claimed.
- COVERAGE: turbo.rs Fence arm — executed (promoted test stats prove inline retirement; sabotage proves the path
  is live). page_unit.rs `unit_compiles` + Fence arm — executed by the jit-translate random pages (sabotage d).
  tools/perf/desktop-latency.mjs `--root-setup` — waived: tooling for the browser measurements, no runtime effect.
- NOTE (no-fire, informational): units evidence is counter-only by design, so unit-side FENCE correctness on the
  desktop rests on the final state digest plus the jit-translate per-call interpreter comparison.
- SUITE: promoted the core test above (crates/core/src/turbo_equivalence_tests.rs); fmt clean, `cargo clippy -p
  wasm-vm-core --release --lib --tests --features trace -- -D warnings` clean.
