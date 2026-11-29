---
id: E4-T40c12
epic: 4
title: Blocks of uncompiled pages skip the page-unit lookup between counts
priority: 0.38769291
status: implemented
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
128, so small thresholds (the tests', the CLI's 256 → 4) behave as before or nearly. Skipping can only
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
