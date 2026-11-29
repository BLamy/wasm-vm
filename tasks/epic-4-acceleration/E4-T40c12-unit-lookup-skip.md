---
id: E4-T40c12
epic: 4
title: Blocks of uncompiled pages skip the page-unit lookup between counts
priority: 0.38769291
status: verified
depends_on: [E4-T40c4]
estimate: S
risk: high
capstone: false
---

## Why

With page units on, the turbo loop calls `turbo_unit` at every block entry, and for a page that is still
counting toward the threshold that call does the whole lookup — the page map (`get_or_insert_with`),
`check_world` with two layout keys, the host epoch — only to count one entry and run nothing. On the
warm desktop (2 B instructions, units 256) there are 123 M block entries in the turbo loop against 41 M
unit calls; in the browser's named profile `turbo_unit` alone was ~14% of the worker's busy time.

## Boundary

`crates/core`: `DecodedBlock` gains a skip countdown (`unit_skip`, derived host state, never serialized).
When a lookup finds the block's page still counting (or its entry missing from the page's unit), the block
skips its next `S` entries with a single decrement, and each lookup counts `S + 1` entries (page count and
unit misses), so thresholds keep their meaning. `S = min(threshold / 64, 63)` — 0 below a threshold of
64 (corrected after verification: 64–127 give 1), so small thresholds (the tests', the CLI's 256 → 4) behave as before or nearly. Skipping can only
delay when a unit takes over; units never change guest-visible state.

## Deterministic acceptance

- jit-translate / jit-runtime page-unit suites and the core turbo suite pass.
- `UNITS=256 tools/perf/turbo-equivalence.sh` and `decoded-cache-equivalence.sh` at 2 B: EQUIVALENT.
- `node tools/perf/browser-units-digest.mjs` on the built bundle (thresholds 2, 256, 131072): EQUIVALENT.
- Browser, same machine, interleaved against the E4-T40c4 bundle at the default threshold: click present
  median lower by a stated margin; `node -e`, key echo and idle not worse.

## Adversarial verification

- A block whose page compiles while the block is skipping must still reach the unit (after at most `S`
  entries) — the unit share of retired instructions must not collapse.
- Page invalidation / generation change while blocks hold skip counts.
- Threshold < 128: identical counting to before (skip 0).

## Verification log

### 2026-11-29 — worker — implemented (claim)

Commit `352d9f52a` (crates/core: `dispatch.rs` field, `turbo_units.rs` skip/weight, `turbo.rs` gate at the
top of `turbo_unit`; web/dist rebuilt by the hook).

- `evidence/e4-t40c12/tests.log` — jit-runtime, jit-translate `page_unit` and the core turbo suite (100)
  pass; fmt and clippy (`--lib`) clean.
- `evidence/e4-t40c12/turbo-equivalence-units.log` — warm desktop, 2 B instructions, units 256 (skip 4):
  EQUIVALENT, trace `45559d4d1d274649`, state `558c3f8d…f0cc18` (identical to E4-T40c9/c10). Turbo-loop
  block entries 119.2 M (123.4 M at E4-T40c9). Units: share 77.7% (unchanged), calls 38.3 M (41.2 M),
  compiled 6,415 (4,975) and invalidated 5,019 (3,790) — more recompiles, since a lookup now adds 5 to a
  compiled page's miss count at once.
- `evidence/e4-t40c12/decoded-cache-equivalence-units.log` — EQUIVALENT at 4096 / 16384 / 262144,
  CACHE-INDEPENDENT.
- `evidence/e4-t40c12/browser-units-digest.log` — this commit's web/dist pkg on V8: interpreter reproduces
  itself; thresholds 2 (skip 0), 256 (skip 4), 131072 (skip 63) all MATCH `168c4697…c0c3f4`; at 131072 units
  retire 1,281 M of 1.5 B (1,274 M before — no starvation).
- Browser, interleaved against the E4-T40c4 bundle (`evidence/e4-t40c12/sab-{skip,c4}-{1,2}.{json,log}`,
  `--scenarios click,type,node --n 15`, default threshold 131072): click present median 152.3 / 149.8 ms
  against 159.8 / 155.8 (≈5% faster); `node -e` 791 / 791 ms against 859 / 859 (≈8% faster); key echo
  present 17.3 / 16.9 against 16.4 / 17.8 (parity, one frame). Unit counters over each session comparable
  (calls 17.0 / 17.1 M vs 16.9 / 17.0 M).

Demonstrates: with page units on, block entries into uncompiled pages no longer pay the page lookup, which
makes clicks and Node faster in the browser without changing guest-visible state or starving units.

### 2026-11-29 — verifier — VERDICT: verified

Fresh session against `352d9f52a` (HEAD `382787fe4`; `git diff 352d9f52a HEAD -- crates web/dist` empty). Predictions
written first: `evidence/e4-t40c12/verifier/predictions.md`.

- P1 guest invisibility — HELD. The gate (`turbo.rs:293-298`) returns `UnitRun::NotRun` before `resv`, `page_units`,
  `remaining_work`, `tally` or `deferred` are touched, and the caller's `NotRun` arm is a no-op. `grep -rn unit_skip
  crates/` hits only dispatch.rs:353/444 (field, ctor), turbo.rs:294/296 (gate), turbo_units.rs:298/326/362 — no
  snapshot, restore, digest or trace code reads it. Stale blocks: a dropped block only lingers in a successor memo
  that is used only while `live` in the current generation; even if re-entered, a skip only delays a unit.
- P2 skip only on Cold — HELD. Set only on the `Found::Cold` arm of `page_unit_for` (turbo_units.rs:361-364);
  `Found::Unit`, layout-key mismatch and `Found::Compile` (incl. declined) never set it. Cold comes from counting
  below threshold, a generation mismatch (slot released, recount from 0) or an entry offset missing from the unit
  (misses += S+1). The last can re-arm the skip on a compiled page's off-unit entry forever — those entries were
  Cold before too. More recompiles from weighted misses (native 256: 6,415 vs 4,975; browser 131072: 225 compiled /
  59 invalidated) carry no stated budget and units retire *more* (1,281 M vs 1,274 M); not a finding.
- P3 skip values — FAILED (literal), immaterial. `unit_skip(t) = (t/64).min(63)` is 1 for t = 64..127, so the
  Boundary text, the `unit_skip` doc comment and the adversarial angle "threshold < 128: skip 0" are wrong for that
  range (true below 64). No caller uses it (thresholds in tree: 2 in every test, 256 CLI, 131072 browser) and it is
  guest-invisible: threshold 64 digest MATCH (below). Follow-up: say "below 64" in the comment, or gate on
  `t < 128` if exact counting up to 127 is wanted. Not a refutation of the product claim.
- P4 deterministic tests — HELD. `cargo test -p wasm-vm-core --lib --release turbo`: 100 passed
  (`verifier/core-turbo.log`); `cargo test -p wasm-vm-jit-runtime --release`: all suites ok, 0 failed
  (`verifier/jit-runtime.log`; the one ignored test was already ignored).
- P5 browser digest — HELD. `node tools/perf/browser-units-digest.mjs web/dist/pkg 1500000000 2,256,131072`
  (`verifier/browser-units-digest.log`): all three MATCH `168c4697…c0c3f4`, byte-identical stats to the worker's log;
  units retire 1,281,433,501 of 1.5 B at 131072. web/dist/pkg wasm did change in `352d9f52a` (2812412 -> 2812577 B).
- P6 novel attack — HELD. Same script at 700 M with thresholds 64 / 128 / 8192 (skips 1, 2, 63-capped;
  `verifier/novel-digest-700M.log`): all MATCH `ae876486…3823ea`; units retire 673.8 / 669.6 / 640.3 M of 700 M.
- P7 sabotage — HELD (with a sufficiency gap, now closed). Gate made to return `NotRun` without decrementing: the
  whole existing `page_units` suite still passes (threshold 2 → skip 0, the gate is never armed), so nothing caught
  starvation. Promoted `crates/jit-runtime/tests/e4_t40c12_verifier.rs` (thresholds 128/256/1024/8192, state equal
  to a no-unit control after every 100k call, `compiled >= 1` and units retire > half) fails under the sabotage
  ("threshold 128: nothing compiled", `verifier/sabotage-no-decrement.log`) and passes restored (units retire
  32.70–32.89 M of 32.90 M; `verifier/promoted-test.log`). turbo.rs restored byte-exact; `git diff crates/core` empty.
- P8 browser — HELD. One interleaved pair, quiet machine, served wasm hashes confirmed (:8163 = HEAD's
  web/dist `a24242cd…`, :8160 = E4-T40c4 `b34c2b81…`), `--scenarios click,node --n 15`: click present median 152.1
  vs 162.4 ms (6% faster), `node -e` 792.1 vs 845.8 ms (`verifier/sab-{skip,c4}-v1.{json,log}`). Consistent with
  the worker's two pairs.
- COVERAGE — every hunk executed: the gate's decrement path and the `Found::Cold` set (any threshold ≥ 64 run
  above, sabotage proves the gate path is live), weighted `Counting`/`misses` (compiles and invalidations at 128+),
  `unit_skip()` at every threshold. The field/ctor and `cfg_attr` are declarations (waived).
- SUITE — promoted the deterministic starvation/equivalence test above. Discarded the browser numbers (machine
  dependent, no budget beyond "lower").
