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
