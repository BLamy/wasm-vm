---
id: E4-T40c2
epic: 4
title: Page-unit compiler — one wasm function per hot guest code page, differential-tested natively
priority: 0.387691
status: verified
depends_on: [E4-T40c1]
estimate: S
risk: high
capstone: false
---

## Boundary

`crates/jit-translate` (or a new module beside it): translate the decoded blocks of one physical code page
into one wasm function that dispatches by entry offset (`br_table`), follows in-page branches and fall-throughs
inside the function, checks the retire budget/horizon at block entries, re-validates the page's fetch-TLB entry
at each in-page block entry, and returns `retired | exit reason | next pc` on anything it does not handle (the
interpreter runs it). The machine state contract is E4-T40c's prototype's (`turbo_jit.rs`): registers, PC, fast
TLB, RAM and the dirty/code-page bitmaps in place, nothing copied.

## Deterministic acceptance

Native differential tests: for generated and recorded block sets, executing the compiled page function (in the
native wasm runtime the JIT tests already use) and interpreting the same instructions give identical register,
memory and retired-count results, including SMC inside the page, a TLB change between entries, and budget exits.

## Verification log

### 2026-11-28 — worker — implemented (claim)

Commit `71a338003` (on `fdff8d585`, the page-visit diagnostic). Commands, at that head:

    cargo test -p wasm-vm-jit-translate --test page_unit --release -- --nocapture --test-threads 1
    cargo test -p wasm-vm-jit-translate --release            # all jit-translate suites
    cargo clippy -p wasm-vm-jit-translate --all-targets --release -- -D warnings
    cargo clippy -p wasm-vm-core --lib --release -- -D warnings
    cargo test -p wasm-vm-core --lib --release               # 511 pass; gpu_transfer_full_frame_native_budget
                                                             # is a wall-clock budget that also fails without
                                                             # this change under load, passes alone
    cargo build --target wasm32-unknown-unknown -p wasm-vm-core -p wasm-vm-jit-translate --release

Evidence: `evidence/e4-t40c2/page-unit-tests.log` (6 passed, with the per-test tallies).

What it is. `jit_translate::page_unit::compile_page(frame, blocks, layout)` builds one module per physical
page whose `run(entry_offset, budget, horizon, load_ctx, store_ctx, pmp_rev, fetch_ctx) -> i64` works on the
machine in place through a `wasm_vm_core::turbo_jit::TurboLayout` and returns a packed `UnitExit`. Contract
in `crates/core/src/turbo_jit.rs`: whole blocks within the budget only; after the first block, the horizon
and the page's fetch-TLB entry (tag, stamp, PMP revision, maps to the unit's own frame; hit counted as
`enter_block` counts it) are checked at every block entry; in-page transfers stay in the unit; exits are
BOUNDARY / BAIL (block, op) / CODE_WRITE (block, op, frame in the exit cell). Caller hooks for c3:
`turbo_unit_entry`, `turbo_unit_inputs` (None with a trigger armed or a reservation live),
`turbo_unit_resume`, `turbo_unit_code_write`, `turbo_unit_boundary`, `turbo_unit_wrote_registers`,
`decoded_blocks_in_frame`.

What the recording demonstrates. `tests/page_unit.rs` builds machine B with every allocation in an arena
that *is* the units' wasm memory (a provider module defines it through the engine's memory creator; the test
asserts the memory's base is the arena), so the bytes under test are the browser's. At every block boundary
B calls a freshly compiled unit for its page; machine A interprets exactly the retired count; then
registers, PC, all RAM, TLB hits and the dirty-page set (pages cleared by a committed epoch before each call)
are compared. Tallies: generated programs (60 seeds × M-mode, S-mode/Sv39, aliased VA) — 1,453 calls,
234,861 instructions, up to 3,821 per call; compiled C (`fixtures/page_unit_c`, gcc -O2 rv64gc, four
pages, switch jump table in .rodata) — 433 calls, 739,120 instructions, up to 71,068 per call, units ran
in all four pages; bails (fence, counter read, misaligned, TLB misses), code-page stores with invalidation,
sfence.vma between entries, budgets 1..40 and horizons 0..29 all exercised and asserted to occur.
Sabotage: dropping the fetch-hit count, making SRAIW logical, skipping the dirty mark, skipping the
code-filter test, and returning 0 for a divide by zero each fail the suite (the dirty-mark one only after
the per-call epoch was added; it was missed before).

Not in scope here: the turbo loop does not call units yet (c3); no browser change (c4).

### 2026-11-28 — verifier — VERDICT: refuted

Fresh session. Diff `a12330f40..71a338003` (web/dist ignored). Host rr waived (2026-09-01 policy). The
semantic claim held under every attack; the refutation is a build regression the diff introduces into
the `make ci` gauntlet, which a fix in `crates/core` must clear (implementation code: not mine to edit).

Findings (blocking):
- F1 zicsr-stub build — FAILED. Predicted the diff leaves `--features zicsr-stub` compiling (it gates
  `pub mod turbo_jit` on `not(zicsr-stub)`). Observed `error[E0433]: cannot find turbo_jit in crate` at
  `crates/core/src/tlb.rs:541-542`: `Tlb::turbo_jit_geometry` (this diff, tlb.rs hunk @@ -533) is not
  gated but names `crate::turbo_jit::FastTlbGeometry`. Baseline `a12330f40`: `cargo test --release -p
  wasm-vm-core --features zicsr-stub --test riscv_tests` → `ok. 3 passed`; head `71a338003`: does not
  compile. Breaks `make test-riscv` (E0-T19 rv64ui-p gate, in `make ci`) and the wasm-pack zicsr-stub
  run. Evidence: `evidence/e4-t40c2/verifier/zicsr-stub-build-regression.log`. Demand: gate the hook
  (and the other `turbo_jit_addrs`/`code_filter_addrs`/`parts`/`note_external_write`/`turbo_unit_exit`
  additions as needed) on `not(feature = "zicsr-stub")`; rerun `make test-riscv`.
- F2 misplaced insertion — FAILED. `crates/core/src/dispatch.rs:465-475`: `is_live` was inserted between
  `op_deferrable`'s doc comment / `#[cfg_attr(feature = "zicsr-stub", allow(dead_code))]` /
  `#[inline(always)]` and its `fn`, so those now apply to `is_live`; the turbo loop's per-op
  `op_deferrable` lost `#[inline(always)]` and its zicsr-stub dead-code allow (under zicsr-stub `mod turbo`
  is compiled out, so it becomes a new dead-code lint for the `make clippy` stub line). Demand: move
  `is_live` (with its own doc) after `op_deferrable`, restoring the original attributes.

Predictions (all HELD; carry forward unchanged unless page_unit.rs / turbo_jit.rs semantics change):
- P1 register writeback on every exit — HELD. Read: `writeback()` precedes every `ret`/`br` out of a
  block (bail_if, after_store CODE_WRITE, block-end bail, branch, jal, jalr, fall-through); prologue exits
  precede any write. Run: registers compared after every call (worker suite + verifier tests).
- P2 dispatch depths — HELD. Block k's code sits inside n-1-k labels + exit block + loop: `depth(false)
  = n-1-k (+1 in branch arms)`, loop = +1, `goto_dynamic` +1 inside its `if`. Every module validated by
  wasmparser; in-page loops over cap fall-through, branch, jal and jalr all exercised (below).
- P3 fetch re-validation + hit accounting at in-page entries — HELD. Same tag/stamp/pmp test and
  `hits += (stamp & mask) < ARCH_SLOTS` as `Tlb::fast_lookup` via `fetch_xlate`; hits compared after each
  call in S-mode. COVERAGE GAP found and closed: removing the whole in-unit fetch check (sabotage S1)
  passed all 6 worker tests; the promoted test `verifier_without_a_fast_fetch_entry_a_unit_never_enters_a_second_block`
  (fast path disabled fresh → tag mismatch; disabled after warm-up → stamp mismatch) fails under S1.
- P4 budget/horizon — HELD. `ret + n > budget` before every block, `ret >= horizon` before every
  non-first block — the turbo loop's `tally.retired >= horizon` test; a block that would cross the budget
  is left to the interpreter at its boundary (same end state). Worker test budgets 1..40, horizons 0..29.
- P5 M-extension corners — HELD. Promoted test runs all 196 pairs of 14 corner operands (0, ±1, ±2,
  i64::MIN/MAX, i32::MIN/MAX, 0xFFFFFFFF, 0x80000000, 2^32, …) through MUL/MULH/MULHSU/MULHU/DIV/DIVU/
  REM/REMU and the five W forms in M, S and aliased-S mode and checks B's stored results against an
  independent i128 reference (not only against A). Sabotage S2 (MULHSU as unsigned) fails it and 5
  worker tests.
- P6 jalr target before rd — HELD. Promoted `verifier_jalr_link_order_odd_immediate_and_page_exit`
  (`jalr x5, 0(x5)`, `jalr x9, 1(x8)` odd immediate masked, in-page return via `jalr x0, 1(x5)`, exit
  out of the page through a register). Sabotage S3 (rd written before rs1 read) passed all 6 worker
  tests and fails only this test.
- P7 compressed offsets / page edge / 128-op cap — HELD. Promoted `verifier_blocks_ending_at_the_page_edge`
  (block ending in two c.addi at 0xFFC/0xFFE, no terminator, `goto_static(4096)` → boundary; both pages
  ran units) and `verifier_op_cap_falls_through_inside_the_unit` (128-op block falling through to its
  in-page successor; a call retired ≥ 404).
- P8 x0 destinations — HELD. `mulh x0`, `div x0, x1, x0`, `lw x0` (access + hit still happen), `addi x0`
  in the M test; x0 never written (`set` skips rd 0; the load probe still runs, matching turbo_step).
- P9 harness not vacuous — HELD. The unit's wasm memory is the arena machine B lives in (asserted
  `data_ptr == arena_base`); A and B are separate machines; RAM/regs/PC/hits/dirty compared after every
  call; the M test checks B against a Rust reference; S1–S3 show the comparisons can fail.
- P10 recorded fixture — HELD. `fixtures/page_unit_c/build.sh` rebuilt in `wasm-vm-sway-build` from a
  scratch copy: `work.bin` byte-identical, entry `0000000080010000`.

Coverage: executed — all page_unit.rs emit paths for the compiled op set, every turbo_jit.rs hook
(code-write invalidation: SMC test flushes > 0), dispatch/regs/ram/tlb/turbo address hooks. Waived —
prologue PMP-revision and frame-mismatch checks and the probe's RAM range bail (defensive mirrors of
`fast_lookup`/slice check, unreachable within one call: nothing in a unit changes TLB/PMP, and a fast
entry only covers RAM); `dirty == None` / `code_filter == None` layouts (compile-time omission);
`turbo_unit_inputs` → None on a live reservation (guard for c3's caller; no LR/SC here); `page_visits`
counter + boot.rs line (diagnostics, not machine state). Dead (minor, non-blocking) — `UnitExit::pack`
has no caller; use it in c3 or delete.

Observation for c3 (not a finding here): the packed return adds `ret` into a 32-bit field, so a call
must be given `budget < 2^32` or `retired` overflows into `status`.

Cold clone: `git worktree add --detach … 71a338003`, `env -i` (no RUSTFLAGS/CARGO_*/RUST_LOG), separate
CARGO_TARGET_DIR → `6 passed`, tallies identical to the worker's log
(`evidence/e4-t40c2/verifier/cold-worktree-71a338003.log`).

SUITE: promoted five tests into `crates/jit-translate/tests/page_unit.rs` (`verifier_*`; `drive` now
borrows the machines so a test can inspect B afterwards). Full suite with them: 11 passed
(`evidence/e4-t40c2/verifier/page-unit-with-attacks.log`); sabotage matrix in
`evidence/e4-t40c2/verifier/sabotage.log`.

Re-verification after F1/F2 are fixed: if page_unit.rs and turbo_jit.rs semantics are unchanged, carry
P1–P10 forward; rerun `make test-riscv`, the zicsr-stub clippy line, and the page_unit suite at the new head.

Commands: `cargo test -p wasm-vm-jit-translate --test page_unit --release -- --nocapture --test-threads 1`
(head, cold worktree, and with promoted tests); `SAB={0,1,2,3} cargo test … --test page_unit` against
temporary env-gated mutations of page_unit.rs (reverted; `git diff 71a338003 -- crates/jit-translate/src
crates/core` empty); `cargo clippy -p wasm-vm-core --no-default-features --features std,trace,zicsr-stub
--lib`; `cargo test --release -p wasm-vm-core --features zicsr-stub --test riscv_tests` (baseline and
head); `cargo clippy -p wasm-vm-jit-translate --all-targets --release -- -D warnings`; `cargo fmt --all
--check`; fixture rebuild via build.sh in a scratch copy.

### 2026-11-28 — worker — round 2 (response to the refutation)

Commit `270d3dc6c`. No change to the semantics of `page_unit.rs` or of the `turbo_jit.rs` hooks (only
`UnitExit::pack` deleted, the dead code the verifier named), so P1–P10 carry forward.

- F1 — fixed. The new core hooks (`Tlb::turbo_jit_geometry`, `Ram::turbo_jit_addrs`, `XRegs::turbo_jit_addrs`
  / `note_external_write`, `BlockCache::code_filter_addrs`) are `cfg(not(feature = "zicsr-stub"))`;
  jit-translate has a `zicsr-stub` feature (forwarded by `crates/wasm`'s) that leaves `page_unit` and its
  test out. `make test-riscv` then reached the wasm-pack run, which failed on `turbo_stats`/`turbo()` in
  `crates/wasm/src/lib.rs` — compiled out under the stub since E4-T40b (aa45bc340), so pre-existing; gated
  the same way. `make test-riscv` exit 0 (`evidence/e4-t40c2/test-riscv-round2.log`).
- F2 — fixed. `is_live` follows `op_deferrable`, which has its doc, `#[inline(always)]` and the dead-code allow.

Gates at `270d3dc6c`: `make test-riscv` (exit 0); `cargo fmt --check` (core, jit-translate, wasm);
`cargo clippy --release -- -D warnings` for core `--lib`, jit-translate `--all-targets`, wasm `--lib` (clean);
`cargo test -p wasm-vm-jit-translate --test page_unit --release` 11 passed, with the verifier's five
(`evidence/e4-t40c2/page-unit-round2.log`); wasm32 build of `wasm-vm-wasm`.
Noted for c3: a call's budget must stay below 2^32 (the packed retired count is 32 bits).

### 2026-11-28 — verifier (round 2) — VERDICT: refuted

Fresh session, incremental re-verification of `1549f6351..270d3dc6c` (web/dist ignored) at head `430000fd2`.
P1–P10 carried forward HELD: `git diff 71a338003..HEAD -- crates/jit-translate/src/page_unit.rs` is empty;
`crates/core/src/turbo_jit.rs` differs only by the deletion of `UnitExit::pack` (no caller anywhere in `crates/`).

- R1 F1 `make test-riscv` — HELD. Predicted exit 0 with the wasm32 rv64ui run passing. Observed exit 0,
  `rv64ui_p_suite_passes_on_wasm32 ... ok` (`evidence/e4-t40c2/verifier-r2/test-riscv.log`). Gating matches:
  `pub mod turbo_jit` is `cfg(not(zicsr-stub))` (core lib.rs:74) and its only callers of the five gated hooks are
  inside it (turbo_jit.rs:145-149, 242), so nothing a non-stub build needs is gated out.
- R2 non-stub gates — HELD. `cargo clippy --release -- -D warnings` for core `--lib`, jit-translate
  `--all-targets`, wasm `--lib`: all exit 0. `cargo build --target wasm32-unknown-unknown -p wasm-vm-wasm --release`:
  exit 0. `cargo fmt --all --check`: exit 0.
- R3 crates/wasm/src/lib.rs — HELD. The non-stub body of `jit_stats_object`'s turbo section is textually
  identical, only wrapped in a `#[cfg(not(feature = "zicsr-stub"))]` block; `set("turbo", …)` still runs last.
- R4 F2 — HELD. `op_deferrable` has the doc, `#[cfg_attr(feature = "zicsr-stub", allow(dead_code))]` and
  `#[inline(always)]` it has at `a12330f40` (dispatch.rs:465-470); `is_live` follows with its own doc. The stub
  clippy line has no `op_deferrable` lint.
- R5 stub clippy line (`make clippy` line 2) — HELD as baseline. Exit 101 at head with exactly the 5 dead-code
  errors (session_clock.rs, session_clock/sources.rs, session_devices.rs) it gives at base `a12330f40`
  (`stub-clippy-head.log` vs `stub-clippy-base-a12330f40.log`). This is the known baseline exception (E5-T37a, e9
  gauntlet `-A dead_code` waiver), so no finding.
- R6 page_unit suite — HELD. `cargo test -p wasm-vm-jit-translate --test page_unit --release`: `11 passed`.
  Under `--features zicsr-stub` it builds and runs 0 tests, as intended.
- F3 novel attack, feature forwarding — FAILED. Predicted every crate that forwards `wasm-vm-core/zicsr-stub` and
  links jit-translate still compiles. Observed `cargo check -p wasm-vm-cli --features zicsr-stub` → exit 101,
  `error[E0432]: unresolved import wasm_vm_core::turbo_jit` in `wasm-vm-jit-translate`
  (`evidence/e4-t40c2/verifier-r2/cli-zicsr-stub-head.log`). At base `a12330f40` the same command exits 0
  (`cli-zicsr-stub-base-a12330f40.log`). Cause: round 2 keys `page_unit` on jit-translate's *own* `zicsr-stub`
  feature (jit-translate/src/lib.rs:48, tests/page_unit.rs:1), but only `crates/wasm` forwards it.
  `crates/cli`'s `zicsr-stub = ["wasm-vm-core/zicsr-stub"]` reaches jit-translate through `wasm-vm-jit-runtime`,
  which has no such feature, so core loses `turbo_jit` while `page_unit` still imports it. The same break shows with
  `cargo check -p wasm-vm-jit-translate --features wasm-vm-core/zicsr-stub` (`jit-translate-core-stub-only.log`).
  Demand: make every core-stub build compile again. Either forward the feature along cli → jit-runtime →
  jit-translate, or key `page_unit` on something that follows core's feature rather than jit-translate's own.
  Then show `cargo check -p wasm-vm-cli --features zicsr-stub` exits 0, and rerun `make test-riscv` and R2.

SUITE: no new tests promoted. The five round-1 `verifier_*` tests remain and pass.

Re-verification: R1–R6 and P1–P10 carry forward if the fix touches only Cargo features/cfg attributes.

Commands: `git diff 1549f6351..270d3dc6c`; `git diff 71a338003..HEAD -- crates/jit-translate/src crates/core/src/turbo_jit.rs`;
`make test-riscv`; the three clippy lines and the wasm32 build above; `cargo fmt --all --check`; `cargo test -p
wasm-vm-jit-translate --test page_unit --release` (with and without `--features zicsr-stub`); `cargo clippy -p
wasm-vm-core --no-default-features --features std,trace,zicsr-stub --lib -- -D warnings` at head and in a
detached worktree at `a12330f40` (separate CARGO_TARGET_DIR); `cargo check -p wasm-vm-cli --features zicsr-stub`
at head and at `a12330f40`.

### 2026-11-28 — worker — round 3 (response to F3)

Commit `e08f639f7`. Cargo features and cfg only, plus the stub-build hook bodies; `page_unit.rs` emission
and the non-stub `turbo_jit.rs` hooks are unchanged, so P1–P10 and the round-2 F1/F2 results carry forward.

- F3 — fixed at the root rather than by forwarding a feature through every path: core's `turbo_jit` module
  is now always compiled (its types need nothing the stub removes); under `zicsr-stub` its Machine hooks
  report nothing to run and `turbo_jit::COMPILED_TIER` is `false`. jit-translate's own `zicsr-stub`
  feature (round 2) and its forwarding from `crates/wasm` are gone; the page_unit tests return early when
  `COMPILED_TIER` is false.
- `evidence/e4-t40c2/stub-builds-round3.log`: `cargo check -p wasm-vm-cli --features zicsr-stub`,
  `cargo check -p wasm-vm-jit-translate --tests --features wasm-vm-core/zicsr-stub`,
  `cargo check -p wasm-vm-wasm --features zicsr-stub`, `make test-riscv` — all exit 0.
- Normal build at the head: `cargo fmt --all --check`; clippy `-D warnings` clean for core `--lib`, wasm
  `--lib`, cli `--bins`, jit-translate `--all-targets`; page_unit 11 passed; wasm32 build of wasm-vm-wasm.
  Stub clippy of core shows only the baseline session_clock/session_devices dead-code errors.

### 2026-11-28 — verifier (round 3) — VERDICT: verified

Fresh session, incremental re-verification of `f180fff1c..e08f639f7` (web/dist ignored) at head `56da977f2`.
Evidence: `evidence/e4-t40c2/verifier-r3/`.

- V1 F3 fixed — HELD. Predicted all four named stub commands exit 0. Observed (`stub-builds.log`, `test-riscv.log`):
  `cargo check -p wasm-vm-cli --features zicsr-stub` 0; `cargo check -p wasm-vm-jit-translate --tests --features
  wasm-vm-core/zicsr-stub` 0; `cargo check -p wasm-vm-wasm --features zicsr-stub` 0; `make test-riscv` 0
  (`rv64ui_p_suite_passes_on_wasm32 ... ok`). Feature hunt: only `crates/cli` and `crates/wasm` forward
  `wasm-vm-core/zicsr-stub` (the other `zicsr-stub` Cargo.toml hits are scratch crates under `evidence/`, outside the
  workspace). Also exit 0: `cargo check -p wasm-vm-cli --all-targets --features zicsr-stub`, `cargo check -p
  wasm-vm-jit-runtime --features wasm-vm-core/zicsr-stub` (`jit-runtime-lib-stub.log`). `cargo check -p
  wasm-vm-jit-runtime --all-targets --features wasm-vm-core/zicsr-stub` fails only in test `e9_deterministic_replay` on
  `session_profile`/`install_full_software_session`. Those are gated `cfg(not(zicsr-stub))` in core lib.rs:60-61, and
  this task never touched them (`git diff a12330f40..HEAD -- crates/jit-runtime` is empty). That failure predates the
  task, so it is not a finding.
- V2 non-stub unchanged — HELD. `git diff 270d3dc6c..e08f639f7 -- crates/jit-translate/src/page_unit.rs` is empty.
  In `crates/core/src/turbo_jit.rs` the diff only adds `#[cfg(not(feature = "zicsr-stub"))]` on `rebase` and on the
  real `impl Machine`, the `COMPILED_TIER` const, and a new `#[cfg(feature = "zicsr-stub")]` impl block. No line of
  the real impl changed. The stub block cannot be selected in a normal build: it is gated on the feature, and the two
  impls are mutually exclusive or the method names would collide. The hooks have no production caller: a grep for
  `turbo_unit_|turbo_layout|decoded_blocks_in_frame|COMPILED_TIER|page_unit::` outside turbo_jit.rs and the page_unit
  source and test finds only the `turbo_unit_exit` field. COMPILED_TIER is true in a normal build: `cargo test -p
  wasm-vm-jit-translate --test page_unit --release -- --nocapture` gives `11 passed`, with tallies `generated: calls
  1453, retired 234861`, `compiled C: calls 433, retired 739120`, `verifier M corners: calls 21, retired 20931`
  (`page-unit-normal.log`). So the early return did not fire. Under core's stub the same suite gives 11 passed in
  0.00s (`stub-builds.log`), which is the intended skip.
- V3 normal gates — HELD (`clippy-wasm32.log`, `fmt.log`). `cargo fmt --all --check` 0. `cargo clippy --release -- -D
  warnings` exits 0 for core `--lib`, wasm `--lib`, cli `--bins` and jit-translate `--all-targets`. The wasm32
  release build of wasm-vm-wasm exits 0. Core's stub clippy exits 101 with exactly the 5 baseline dead-code sites
  (session_clock.rs:209/523, sources.rs:357/789, session_devices.rs:270). The `-->` list is identical to round 2's
  `stub-clippy-base-a12330f40.log`, and there is no turbo_jit lint.
- V4 novel attack: signature parity and no_std — HELD. I predicted a stub hook could drift from the real signature,
  or that the now always-compiled module could break core's `no_std` builds. The sorted `pub fn` signatures of the
  two impl blocks differ only by the stub's `{}` bodies. `cargo check -p wasm-vm-core --no-default-features --lib`
  exits 0 with and without `--features zicsr-stub`. The only warnings are the 5 baseline dead-code sites. No
  unused-import or unused-fn warning comes from turbo_jit.rs (`core-nostd-stub.log`).

Carried forward HELD (code and boundary unchanged per V2): P1–P10, round-2 R1–R6, F1, F2.

SUITE: no new tests promoted. The round-3 early-return guards are covered by the tally output above, and the five
round-1 `verifier_*` tests remain and pass.

Commands: `git diff f180fff1c..e08f639f7`; `git diff 270d3dc6c..e08f639f7 -- crates/core/src/turbo_jit.rs
crates/jit-translate/src/page_unit.rs`; the cargo/make commands listed above, each logged under
`evidence/e4-t40c2/verifier-r3/`.
