---
id: E4-T40c12
epic: 4
title: Blocks of uncompiled pages skip the page-unit lookup between counts
priority: 0.38769291
status: in-progress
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
