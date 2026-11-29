---
id: E4-T40c6
epic: 4
title: Page units continue in the next page's unit inside wasm
priority: 0.3876928
status: verified
depends_on: [E4-T40c5]
estimate: S
risk: high
capstone: false
---

## Boundary

A unit that leaves its page at a block boundary, to a virtual page whose fetch-TLB entry is live and whose
physical page has a unit, calls that unit (tail call) instead of returning to the turbo loop; the callee treats
its first block as a later block (horizon and fetch checks, fetch hit), and the retired count, `last` and the
exit's unit identity travel with the call. The machine keeps a frame → unit table in memory the units read.

## Deterministic acceptance

The E4-T40c2/c3 suites pass with chaining (the integration test asserting chained calls happen and multi-page
calls retire more per call), and the warm-desktop `UNITS=256 tools/perf/turbo-equivalence.sh` and
`decoded-cache-equivalence.sh` stay EQUIVALENT / CACHE-INDEPENDENT.

## Verification log

### 2026-11-29 — worker — implemented (claim)

Commit `0ae92010b` (on `10a445982`). Release CLI built after it (the logs record head and binary time).

- `evidence/e4-t40c6/turbo-equivalence-units.log` — warm desktop, 2 B instructions, `UNITS=256`: EQUIVALENT (same
  retired count and state digest as turbo and ordinary). Units retired 77.6 % of the turbo loop's instructions over
  50,962,683 calls with 67,671,769 continuations (before chaining: 112,287,258 calls for 81.3 %).
- `evidence/e4-t40c6/decoded-cache-equivalence-units.log` — EQUIVALENT at 4096 / 16384 / 262144 entries,
  CACHE-INDEPENDENT (77.6 / 89.8 / 96.3 %; 51.0 M / 40.3 M / 25.7 M calls, 67.7 M / 78.1 M / 85.1 M continuations).
- `evidence/e4-t40c6/tests.log` — jit-translate (the E4-T40c2 suite, without a unit table: no chaining) and
  jit-runtime (all suites; `page_units` now installs the host in the arena so units chain, and asserts > 50
  continuations at large budgets: 85 on the compiled C) pass; `make test-riscv` exit 0. fmt, clippy (core --lib,
  jit-translate/jit-runtime --all-targets, cli --bins, wasm on wasm32) and the four zicsr-stub checks are clean.
  (The `panicked` line in the log is `unexpected_engine_trap_after_mmio_fails_closed…`, which catches its panic.)

What changed: `wasm-emit` `return_call_indirect`; `turbo_jit` exit cells 1 (frame of the unit a call ended in) and
2 (continuations), `TurboLayout::unit_table`; `turbo_units` — the table (one u32 per RAM frame, set on install,
cleared on release/clear), `PageUnitHost::chains`, `check_world` at every call from the turbo loop (generation,
host epoch, layout key; a change clears every unit and the table before any unit runs), an epoch change during a
compile forgets the others; `turbo.rs` resolves a bail or code write against exit cell 1's frame; `page_unit.rs` —
`run` takes `ret0`, `last0`, `chained`; a transfer to another virtual page goes to `$chain` (probe the target's
fetch entry, frame index from its RAM offset, table entry), writes registers/hits/PC back, counts, and
`return_call_indirect`s the next unit; every tail records its frame. Hosts: wasmtime (tail calls on; the provider
defines a funcref table, unit `h` at entry `h`; a unit importing the table gets it), browser (`env.table` = the
module's own table). CLI and the integration test install the host in the arena (the table must be reachable).

Browser (E4-T40c4's host, same bundle, not part of this acceptance): clicks with units settle at about 230 ms
(74 MIPS, `evidence/e4-t40c6/browser-clicks-units-30.json`, 30 clicks) against about 200 ms (93 MIPS) without;
before chaining 355–426 ms. Calls per click fell about 3.5×; the remaining cost is per call and per continuation
(`evidence/e4-t40c6/browser-profile-units-named-top.txt`: units 2.0 s at 171 MIPS inside, the call site 0.38 s for
3.1 M calls) — the next task's.

### 2026-11-29 — verifier — VERDICT: verified

Fresh session; diff `git show 0ae92010b -- crates`; `af25b16de` touches no crate (`git diff 0ae92010b HEAD -- crates`
empty). Predictions written before inspecting each state; host rr waived (2026-09-01).

- P1 no chain names a stale or wrong unit — HELD. By reading: the table entry is set only where a slot becomes
  `Compiled` (`turbo_units.rs` after `units.pages.insert`), and zeroed in `release_slot` (every invalidate, rebuild,
  generation/key release, `clear`), in `check_world` on generation/epoch/key change, and in the in-compile epoch
  branch. Nothing changes generation, layout key or epoch *inside* a call: a code write ends the call at the store
  (`UNIT_CODE_WRITE`, before any `$chain`), fence/CSR/satp ops are bails, and the epoch moves only inside
  `host.compile`, which runs outside a call. Free-list reuse: handle `h` freed from frame F zeroes F's entry first,
  so only the new owner G names `h + 1`. Observed: promoted `exits_and_code_writes_inside_a_chain_run_the_same`
  (B rewrites A's code while chained from A, then returns into A by `jalr` → chain into A's slot) equal after every
  call at 4 budget sets × store limits ∞ and 3 (chains 378–772, code_write 6–24, invalidated 25–28, resets 26 at
  limit 3 — the in-compile epoch branch). Sabotage: removing the entry clear in `release_slot` FAILS it
  (`e4_t40c6_verifier.rs:84` "two pages … budgets [1, 2, 3, 5] call 436 … at 0x80010000: TLB hits 601/597") while
  `page_units`, `e4_t40c3_verifier_invalidation` and `e4_t40c5_verifier` all still PASS under that sabotage — the
  worker's suite could not detect a stale chain; the promoted test closes that gap.
- P2 callee first block = a later block (budget, horizon, fetch entry, hit once) — HELD. `first = !P_CHAINED`, so
  `prologue` runs the horizon/fetch_ok check and adds `fetch_arch` for the callee's first block; the caller's
  `$chain` probe drops `arch` and leaves `hits` alone; caller hits are flushed by `tail_state` before the tail call
  and the callee's `hits` local starts at 0. Sabotage: adding the probe's `arch` to the caller's hits FAILS
  `page_units` (`compiled_c…` "Supervisor budgets [1, 2, 3, 7] call 25188: TLB hits 16849/16850";
  `units_survive…` call 3) and both new chain tests.
- P3 ret/last/exit frame across chains — HELD. `ret`/`last` travel as `P_RET0`/`P_LAST0` (budget and horizon stay
  call-relative, so cumulative `ret` is compared correctly); a boundary exit's `op` (the only field `turbo_unit` uses
  for it) is the caller's last block when the callee leaves before entering one, which is the right `before_block`.
  Bail/code write: only the final unit's shared tail runs (`return_call_indirect` replaces the frame) and stores its
  frame in cell 1; `turbo.rs` resolves `exit.block` there and the code-write frame from cell 0. Observed: the
  two-page test bails at `rdtime` in the chained-into B (exit_bail 374–399) and code-writes from B; sabotage
  `frame = block.page_frame` FAILS it (`e4_t40c6_verifier.rs:78` "budgets [1, 2, 3, 5] call 8 (budget 5) at
  0x80011008: PC", left 0x80011008 / right 0x80010ff4).
- P4 frame index and bounds — HELD by reading. `ram_add = addend − ram_base` and the probe already rejects a page
  not wholly in RAM, so `((v<<12)+ram_add)>>12 < ram_len/4096 = frames`; the explicit `>= frames` test is a
  defensive duplicate (waived). Table indexed from `base_frame = ram_base>>12`, the same base `table_entry` uses.
- P5 wasm depths through `$chain` — HELD. `ret` → `depth(true)+2` = `$out`; cross-page gotos → `depth(true)+1` =
  `$chain` end; boundary block `br 2` = `$out`; without a table `$chain` is never targeted. Modules validate under
  wasmtime (tail calls on) in every test; call args match `RUN_PARAMS` order.
- P6 the integration test really chains — HELD. `page_units` installs in the arena: 85 chains at large budgets,
  9 at [1,2,3,7]. The earlier promoted c3/c5 verifier tests install outside the arena and show `chains: 0` in every
  scenario (observed stats) — they did not test chaining; the promoted file adds chaining versions.
- P7 novel attack: one callee reached from two virtual mappings — HELD. Page B called alternately through its own VA
  and an alias gigapage (VA 0x4000_0000), B's `auipc` folded into x12: equal after every call, x12 = 0xe1027d8960
  (= 300·0x80011004 + 300·0x40011004), chains 108–599. Promoted as
  `a_callee_reached_through_two_virtual_mappings_runs_the_same`.
- P8 restore + cache replacement with chaining units — HELD. Promoted `restore_and_cache_replacement…` (gcc work,
  12 calls): chains before the restore > 0 and grow after; resets 2; equal after every call.
- P9 desktop equivalence — HELD. Rerun at 300 M (release CLI rebuilt 02:14 from this head's crates):
  `evidence/e4-t40c6/verifier/turbo-equivalence-units-300m.log` EQUIVALENT, state sha256 9b68d2a1…b0cc equal for
  turbo/ordinary/units, chains=10,257,253 over 7,181,970 calls, 78.6 %. Worker's 2 B logs record head 0ae92010b and
  binary 01:24:32 (commit 01:21:42): fresh; 2 B unit calls 50.96 M vs 112.3 M before chaining (the "more per call"
  criterion; the integration test itself asserts only chains > 50). Desktop shows code_write=0: chained code writes
  are covered only by the promoted test.
- Cold run — HELD. Detached worktree at 0ae92010b, RUSTFLAGS/CARGO_*/RUST_LOG unset, own target dir:
  `cargo test -p wasm-vm-jit-runtime --release --test page_units` 4/4 (`evidence/e4-t40c6/verifier/cold-clone.log`).
- COVERAGE: executed — return_call_indirect, `$chain` (live, probe-miss and entry-0 branches: alias run's boundary
  exits), exit cells 1/2, cell-1 resolution, table set/clear, check_world generation/key branches, in-compile epoch
  branch, wasmtime table grow/set and 2-import instantiation, CLI `in_arena` install and stats (300 M run).
  Waived: `check_world`'s epoch branch (no current host bumps its epoch outside `compile`; defensive for the trait
  contract), the `>= frames` bound (unreachable, see P4), browser host `env.table`/`chains()`/stats (wasm32-only;
  the worker's browser capture reports chains=34,142,536, context only), doc comments.
- Note (no-fire, not a finding): the table's offset is checked only to fit in u32, like the other layout addresses;
  outside the arena it is in practice out of u32 range, so chaining is simply off.
- SUITE: promoted `crates/jit-runtime/tests/e4_t40c6_verifier.rs` (3 tests; clippy `--tests -D warnings` clean);
  both sabotages above restored (`git status crates` clean but the new file).

Commands: `cargo test -p wasm-vm-jit-translate --test page_unit --release` (12/12); `cargo test -p wasm-vm-jit-runtime
--release --test page_units --test e4_t40c3_verifier_invalidation --test e4_t40c5_verifier --test e4_t40c6_verifier`;
sabotage runs as above; `UNITS=256 IMAGE=target/e5-t46/image-sway2/replay-desktop.ext4 bash
tools/perf/turbo-equivalence.sh 300000000 target/units-eq-c6v`.
