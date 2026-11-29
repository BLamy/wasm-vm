---
id: E4-T40c7
epic: 4
title: Page units faster than the interpreter in the browser — direct in-page branches, cheaper entries
priority: 0.3876929
status: in-progress
depends_on: [E4-T40c6]
estimate: S
risk: high
capstone: false
---

## Where it stands (2026-11-29, after E4-T40c6)

Same bundle, Replay desktop, Chrome on the M4 Max (`?pages=2048` against no units): clicks settle at about
230 ms with units (74 MIPS) against about 200 ms without (93 MIPS); `evidence/e4-t40c6/browser-clicks-units-30.json`.
Inside units the guest runs at about 171 MIPS (5.8 ns per instruction; named profile
`evidence/e4-t40c6/browser-profile-units-named-top.txt`); a call from the turbo loop costs about 40 ns and a
continuation about 36 ns more, and the call site itself about 97 ns. V8 tiering is not the limit: an early tier-up
(`--wasm-tiering-budget=2000`, `browser-clicks-units-tiering-budget-2000.json`) follows the same trajectory, and
TurboFan-only is compile-bound.

## Boundary

`crates/jit-translate/src/page_unit.rs` and the turbo loop's call site: transfers between blocks of a page whose
target is known at compile time branch directly (structured control flow over the page's block graph) instead of
through the page-wide `br_table`; per-block checks shrink to what can fail (the budget once per run of blocks that
fit); the turbo loop's per-call work and the entry into a unit get cheaper.

## Deterministic acceptance

The E4-T40c2/c3/c5/c6 suites pass; the warm-desktop `UNITS=256` equivalence scripts stay EQUIVALENT /
CACHE-INDEPENDENT; and in the browser (E4-T40c4's host, same bundle, interleaved) clicks with units are faster
than without by a stated margin — which unblocks E4-T40c4.

## Verification log
