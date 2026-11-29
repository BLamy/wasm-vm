---
id: E4-T40c7
epic: 4
title: Page units faster than the interpreter in the browser — direct in-page branches, cheaper entries
priority: 0.3876929
status: cancelled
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

### 2026-11-29 — worker — progress (not a claim)

Two changes, both with every E4-T40c2/c3/c5/c6 suite passing natively, and neither moved the browser number:
the turbo loop's page-unit state is boxed (it was moved out of and back into the machine around every call),
and in-page transfers to the same block or a later one are direct branches (blocks in page order, each block's
code a loop), so only backward transfers use the dispatch. Clicks with units: about 250 ms at click 20 against
about 195 ms without (same bundle, interleaved runs).

Steady state after 20 warm-up clicks, worker CPU over 8 profiled clicks (named build; the same window and load
with and without units): units on — busy 2,945 ms for 357.5 M guest instructions (units 1,746 ms for 332.7 M:
190 MIPS inside; turbo loop 385 ms, its unit call site 178 ms, the call 166 ms for 2.9 M calls); units off —
busy 2,861 ms for 363.3 M (`evidence/e4-t40c7/profile-units-steady-named-top.txt`,
`profile-interpreter-steady-named-top.txt`). So at steady state the compiled tier does not save CPU: 190 MIPS
inside units against about 127 MIPS for the interpreter while busy, and the overhead around units (the turbo
loop's remaining interpretation and bookkeeping, about 1 s here) cancels the difference. A clear win needs
code inside units several times faster (per-block budget/horizon/first checks hoisted to runs of blocks, the
dispatch for back-edges replaced by structured loops over the page's block graph) and the turbo loop out of the
way for most calls — a larger redesign than this task's boundary; to be split before more work.

### 2026-11-29 — worker — cancelled (premise refuted by a threshold sweep)

This task assumed units needed a structural redesign to beat the interpreter. The measurement that refutes
it: with E4-T40c9 (AMOs compiled) the steady-state loss came from compile churn, not unit code. At
threshold 2048 about 33 pages still compile per click (each new unit starts in V8's baseline tier); at
131072 about 2.5 do. Same bundle, one browser session per setting, 20 clicks then `node -e` x5
(click present median over clicks 11–20 / `node -e` median): no units 165.4 ms / 1.18 s; 32768 165.6 /
0.81; 65536 157.9 / 0.80; 131072 150.6 / 0.82; 262144 151.1 / 0.85; 8192 200.3 / 0.86; 2048 205.6 / 1.03.
So a high threshold makes units faster than the interpreter on both, which is what this task was to
unblock. The remaining ideas (structured back-edges, per-run checks) stay possible follow-ups; E4-T40c4
now depends on E4-T40c9 instead.

