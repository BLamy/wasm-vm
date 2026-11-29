---
id: E4-T40c3
epic: 4
title: The turbo loop runs compiled page units
priority: 0.387692
status: implemented
depends_on: [E4-T40c2]
estimate: S
risk: high
capstone: false
---

## Boundary

`crates/core/src/turbo.rs`: at a block entry whose page has a compiled unit, call it instead of interpreting;
account its retirements exactly as inline interpretation does; fall back on every exit reason. Off by default.

## Deterministic acceptance

`tools/perf/turbo-equivalence.sh` and `decoded-cache-equivalence.sh` give the E4-T40f digest with compiled pages on
(native runtime), and the compiled share of retirements on the desktop snapshot run is reported.

## Verification log

### 2026-11-28 — worker — implemented (claim)

Commit `28b5c6f94` (on `d3814693e`). Commands at that head:

    UNITS=256 IMAGE=target/e5-t46/image-sway2/replay-desktop.ext4 bash tools/perf/turbo-equivalence.sh 2000000000 target/units-eq
    UNITS=256 IMAGE=target/e5-t46/image-sway2/replay-desktop.ext4 bash tools/perf/decoded-cache-equivalence.sh 2000000000 target/units-cache
    cargo test -p wasm-vm-jit-runtime --test page_units --release -- --nocapture
    cargo test -p wasm-vm-jit-runtime --release; cargo test -p wasm-vm-jit-translate --release
    cargo test -p wasm-vm-core --lib --release       # 512 passed
    make test-riscv                                  # exit 0
    cargo fmt --all --check; cargo clippy --release -- -D warnings on core --lib, wasm --lib, cli --bins,
      jit-runtime --all-targets, jit-translate --all-targets (all clean)
    cargo check --features zicsr-stub for cli, wasm; jit-translate --tests and jit-runtime --lib /
      --test page_units with wasm-vm-core/zicsr-stub (all exit 0)
    cargo build --target wasm32-unknown-unknown -p wasm-vm-wasm --release

(The image is a local build whose sha256 is the manifest's wholeImage, as the script checks.)

Evidence (`evidence/e4-t40c3/`):
- `turbo-equivalence-units.log` — the warm desktop snapshot, 2,000,000,000 instructions: ordinary, turbo and
  units runs. turbo and ordinary have the same record-based evidence (fnv `c8de767ef60d7217`); the units run
  (counter-only: no per-instruction records while units run) has the same `trace retired=1999791837` and
  `state sha256=13965c3c…63db63` and the same console output. `EQUIVALENT`. Units: compiled=4867,
  calls=112,287,258, retired=1,624,944,775 = 81.3 % of the turbo loop's retirements.
- `decoded-cache-equivalence-units.log` — the same at decoded-cache sizes 4096 / 16384 / 262144: every run
  EQUIVALENT and `CACHE-INDEPENDENT`; the compiled share is 81.3 / 91.3 / 96.3 %.
- `page-units-tests.log` — `crates/jit-runtime/tests/page_units.rs`: control (turbo, no units) vs subject (units
  after 2 entries), compared after EVERY `run()` call on the run outcome, the whole `save_resume` state
  (registers, CSRs, counters, the `time` shadow, devices, RAM), retired count and TLB hits; budgets
  1,2,3,7 / 64,1000,5,100000 / 1,000,000; compiled C in M and S mode (99.7–99.9 % of instructions through units
  at large budgets); CLINT deadlines at 500 / 20,011 / 60,000 (horizon stops); rdtime + self-modifying code with
  fence.i; a store replaced every 3 instances (host epoch changes, units dropped and recompiled).

What changed. `crates/core/src/turbo_units.rs` (host trait, per-page state, invalidation), `turbo.rs`
(`turbo_unit` at block entry; a zero-record sink runs as the unit capture), `lib.rs` (field, invalidation in
`drain_code_writes_slow`, `set_block_cache`, `set_block_cache_capacity`), `crates/jit-runtime/src/page_units.rs`
(arena allocator, wasmtime host), cli `--page-units`, `turbo-equivalence.sh` `UNITS=`. One change to E4-T40c2's
emitter: a BOUNDARY exit now carries the last completed block and its op count (`op`/`block`), which the turbo
loop needs for the `time` shadow — the integration test found the shadow one tick stale without it.

The recording demonstrates: on the real desktop workload the compiled tier retires most instructions and the
guest ends in the identical state; at the fine grain of the integration test, every observable machine state
after every run call is identical with and without units. Not in scope: the browser (c4).

### 2026-11-28 — verifier — VERDICT: refuted

Fresh session; did not write the code. Diff `d3814693e..28b5c6f94` (web/dist ignored). Host rr waived (2026-09-01).

- P1 "Off by default" / zero-record sink branch (`turbo.rs` `run_turbo`, `RunCapture::Traced(sink) if
  !sink.wants_records()`) — FAILED. Predicted: with NO page-unit host, a public `run_traced` whose sink answers
  `wants_records() == false` still gets one callback per retirement when the turbo loop engages (the documented
  contract in `hart/mod.rs` `step_traced`: "even a sink whose `wants_records()` is false remains an observing
  public traced path"; pinned for the ordinary/cached paths by `crates/core/tests/retirement_capture.rs`).
  Observed: 0 of 3,000 callbacks at `28b5c6f94` (block cache + interrupt batching, turbo entries > 0,
  `page_unit_stats() == None`); the identical test passes at the parent `d3814693e` (3,000). Repro (promoted):
  `cargo test -p wasm-vm-core --release --test e4_t40c3_verifier_false_sink` —
  `crates/core/tests/e4_t40c3_verifier_false_sink.rs:99` "left: 0, right: 3000". The branch changes observable
  behaviour with units off; gate it on a host being installed (`self.page_units.is_some()`), as the JIT path
  gates on `jit_on`, or otherwise keep the observing-sink contract when nothing compiled runs.
- P2 desktop equivalence at the exact head — HELD at 300M. Rebuilt `target/release/wasm-vm` from `28b5c6f94`
  (only the claim commit on top), `UNITS=256 IMAGE=target/e5-t46/image-sway2/replay-desktop.ext4 bash
  tools/perf/turbo-equivalence.sh 300000000`: turbo = ordinary fnv `598964cb68d9a1a6`; units `trace
  retired=299969291`, `state sha256=9b68d2a1…6ab0cc` equal to turbo; share 80.6 %, code_write=0
  (`evidence/e4-t40c3/verifier/turbo-equivalence-units-300M.log`).
- P3 freshness of the worker's 2B logs — NEEDS EVIDENCE. Both 2B logs ran on the `target/release/wasm-vm` built
  at 20:09:36; `crates/core/src/turbo.rs`, `turbo_units.rs`, `lib.rs`, `crates/cli/src/boot.rs`,
  `crates/jit-translate/src/page_unit.rs` and `crates/jit-runtime/src/lib.rs` were all modified 20:11:38–20:13:28,
  after that binary and before the commit (20:43:52). The 2B `turbo-equivalence` / `decoded-cache-equivalence` runs
  are not exact-head evidence; rerun both at the final head.
- P4 deferred accounting on every exit kind — HELD (subject to P1). Read against the inline path: budget
  (`retired <= remaining_work`, whole-block prologue check), horizon (`horizon - tally.retired` in, `tally.retired`
  out), `deferred.pending` and `before_block = pending - op` (BOUNDARY: last completed block's ops, the new emitter
  field; BAIL/CODE_WRITE: ops of the stopping block) match where the inline loop would have set the `time` shadow.
  Sabotage S1 (`before_block = pending` on BOUNDARY): `the_timer_horizon…` and `time_reads…` both FAIL (state
  differs at byte 706) — the worker's test catches it. Sabotage S2 (drop `tally.retired += retired`): the worker's
  `the_timer_horizon_stops_units_where_it_stops_the_loop` still PASSES (interrupts masked, no guest `mip` read: an
  overshot horizon leaves no trace in the post-call state); the desktop script DIVERGES
  (`evidence/e4-t40c3/verifier/sabotage-s2-horizon-tally-100M.log`). The acceptance run has teeth; the
  integration test's horizon case does not — strengthen it (take the timer interrupt, or read `mip`/`time`, so a
  late stop is visible).
- P5 resume cursor after bail / code write — HELD. Bail resumes the named unit block at `op` (exercised, including
  a resumed block already evicted from the cache — `resume_dead_block` on the desktop: same bytes, since any
  write to the frame drops the unit); a code write that drops blocks returns to the run loop; one that drops none
  resumes in place. The last was never executed by the worker (desktop code_write=0; smc writes always hit live
  code); promoted `a_code_write_to_an_old_generation_code_page_resumes_the_running_block` drives it (2,954 /
  2,999 code-write exits, invalidated=0) equal to control after every call.
- P6 invalidation completeness — HELD. Code-byte writes reach `drain_code_writes_slow` (units dropped exactly
  where `flush_page` drops blocks); whole-cache flushes (PMP, restore, `set_block_cache`) are caught by the
  generation check; cache replacement and host replacement `clear()`; layout moves (dirty epoch, tracking toggle)
  by the per-call layout compare. None of the generation / clear / layout / stale-epoch-release paths ran in the
  worker's evidence; promoted `crates/jit-runtime/tests/e4_t40c3_verifier_invalidation.rs` runs each against a
  control after every call: snapshot restore mid-run (generation mismatch), dirty epoch with the fresh bitmap
  inside and outside the arena (layout moved; dirty-page set equal to control's), cache replaced twice with the
  store replaced every 3 instances (clear with stale-epoch handles skipped) — all 4 pass.
- P7 host epoch / stale handles — HELD. `find` resets stale-epoch slots before any call; `release_slot` never
  releases a handle from an earlier epoch (exercised by the promoted cache-replacement test); a compile that
  replaces the store stamps the new epoch.
- P8 the integration test is not vacuous — HELD: units retire 99.7–99.9 % at large budgets, every call compares
  `save_resume`; S1 shows it detects a one-tick shadow error.
- P9 E4-T40c2 contract — HELD. The BOUNDARY exit now ORs `op << 40 | block << 48` of the last completed block;
  c2's tests treat those bits as don't-care on BOUNDARY; `cargo test -p wasm-vm-jit-translate --release` passes.
- COLD — HELD. `git worktree add --detach … 28b5c6f94`, RUSTFLAGS/RUST_LOG unset, separate CARGO_TARGET_DIR:
  `cargo test -p wasm-vm-jit-runtime --test page_units --release` 4 passed
  (`evidence/e4-t40c3/verifier/cold-clone-page-units.log`).
- COVERAGE (hit markers in a scratch copy, `evidence/e4-t40c3/verifier/coverage-*.txt`): executed by worker
  evidence — reservation NotRun, empty BOUNDARY, BOUNDARY with retirements, bail (0 and >0), code write → Exit,
  miss rebuild, declined, compiled-without-entry, drain invalidation, epoch mismatch in `find`. Executed only by
  the promoted tests — code write → Resume, generation mismatch, layout moved, `clear()` of compiled pages,
  stale-epoch release skip. Waived — `Resume` at `at == ops.len()` (the inline `while` simply does not run);
  `U64Map::keys` (used by `clear`, now executed). Dead-by-contract — `blocks.get(..)` None and the `_ =>
  UnitRun::Exit` arm return without `turbo_settle`, so if ever reached they would drop `deferred.pending`:
  settle there or make them `unreachable!`.
- SUITE: promoted `crates/jit-runtime/tests/e4_t40c3_verifier_invalidation.rs` (green) and
  `crates/core/tests/e4_t40c3_verifier_false_sink.rs` (red until P1 is fixed; green at the parent).

Demands: fix P1 (runtime change → rerun the high-risk submission), strengthen the horizon test (P4/S2), rerun
both 2B desktop scripts at the final exact head (P3). Carried forward unchanged unless the touched code moves:
P2 method, P5–P9.

Commands: `cargo test -p wasm-vm-jit-runtime --test page_units --release` (4 passed, also cold);
`cargo test -p wasm-vm-jit-translate --release`; `cargo test -p wasm-vm-core --release --test retirement_capture
--test retirement_capture_verifier`; promoted tests above; `cargo build --release -p wasm-vm-cli`;
`UNITS=256 IMAGE=… bash tools/perf/turbo-equivalence.sh 300000000` (fresh) and 100000000 (coverage and S2
sabotage binaries); `cargo fmt --all --check`; `cargo clippy --release` on both promoted test targets.

### 2026-11-28 — worker — round 2 (response to the refutation)

Commit `6b1055db9`. Runtime change, so the high-risk submission was rerun at this exact head (release CLI built
after the commit from a tree with no other changes to crates/ or tools/perf; the logs record head and binary time).

- Blocking finding (zero-record sink loses callbacks with units off) — fixed: `run_turbo` takes the unit-capture
  path for a `wants_records() == false` sink only when `self.page_units.is_some()`. The verifier's
  `crates/core/tests/e4_t40c3_verifier_false_sink.rs` passes.
- Horizon test that could not fail — `the_timer_horizon_stops_units_where_it_stops_the_loop` now runs in M-mode
  with the machine timer interrupt enabled and taken: a handler re-arms `mtimecmp = mtime + 137` and counts
  interrupts in RAM (364 and 223 taken in the two runs, asserted > 50). Sabotage: deleting
  `tally.retired += retired` now fails it (PC mismatch at the first call).
- Unreachable exits settle — both now call `turbo_settle` before returning `Exit` (with a debug assertion).
- Exact-head evidence — `evidence/e4-t40c3/turbo-equivalence-units-round2.log` (EQUIVALENT, 2 B, units 81.3 %,
  same retired count and state digest `13965c3c…63db63` as turbo and ordinary) and
  `evidence/e4-t40c3/decoded-cache-equivalence-units-round2.log` (CACHE-INDEPENDENT, 81.3 / 91.3 / 96.3 %).
- Tests (`evidence/e4-t40c3/tests-round2.log`): jit-runtime all suites incl. page_units and the verifier's
  invalidation tests, jit-translate all, the false-sink test, `make test-riscv` exit 0 — all pass. Core lib:
  511 pass; `gpu_transfer_full_frame_native_budget` measured 5.03 ms against its 5 ms wall-clock limit on this
  loaded host (it also failed without this task's changes earlier in this session; GPU transfer code is
  untouched). fmt, clippy (core --lib, wasm --lib, cli --bins, jit-runtime/jit-translate --all-targets) and the
  four zicsr-stub checks are clean.
