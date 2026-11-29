---
id: E4-T40c10
epic: 4
title: sstatus / sie / sscratch CSR ops retire inline in the turbo loop
priority: 0.38769293
status: cancelled
depends_on: [E4-T40c9]
estimate: S
risk: high
capstone: false
---

## Why

After E4-T40c9 the largest unit bail class on the warm desktop is CSR access to `sstatus` (1 B
instructions, units 256: csrrs 971 K, csrrci 595 K, csrrc 98 K, csrrsi 88 K of 4.1 M bails) — the
kernel's interrupt save/restore and `SUM` toggling — then `csrrw sscratch` (151 K, trap entry) and
`sie` (30 K). Every CSR op ends a decoded block, and in the turbo loop it goes through the ordinary
executor and then leaves the loop for the run loop, so each one costs a turbo exit and re-entry in
the interpreter, plus a unit exit and re-entry with units on.

## Boundary

`Hart::turbo_step` retires CSRRW/RS/RC/RWI/RSI/RCI on `sstatus`, `sie` and `sscratch` from S or M
mode inline, through the same `Csrs::access` call `execute` makes, writing the old value to `rd` and
finishing the capture with `(rd, old)` as `execute`'s tail does. The turbo loop then recomputes the
data-access context (`sstatus.SUM`/`MXR`), and leaves the loop at that boundary (as the ordinary path
did) when `Csrs::next_interrupt` reports a takeable interrupt (the op set `sstatus.SIE` or a `sie`
bit with the line pending) or the context is unavailable. U mode, other CSRs and `time` stay on the
ordinary path. Diagnostics only: the browser page-unit stats gain `compileMs`, and
`tools/perf/desktop-latency.mjs` logs per-click unit counter deltas.

## Deterministic acceptance

- `turbo_equivalence_tests::supervisor_csrs_retire_inline_and_restores_take_pending_interrupts`:
  S mode, SBI timer deadlines falling due inside masked windows, every encoding, SUM set/clear,
  `sscratch` swaps, `sie` clear/set — turbo equals the general loop under every slicing, traced and
  untraced; CSR ops do not reach the ordinary executor. Sabotage: dropping the `next_interrupt` test,
  or disabling the inline path, fails it.
- Core lib and the core turbo suite pass; jit-translate and jit-runtime page-unit suites pass.
- `UNITS=256 tools/perf/turbo-equivalence.sh` and `decoded-cache-equivalence.sh` on the warm desktop
  at 2 B instructions: EQUIVALENT; fewer turbo entries and slow ops than E4-T40c9.
- Browser steady-state click comparison, interpreter vs `pages=2048` (reported).

## Adversarial verification

- An interrupt that became takeable at the CSR op's boundary must be taken there, not one block later.
- `rd == x0` with CSRRW (read suppressed: `old` = 0 recorded), `rs1 == x0` / `uimm == 0` (no write).
- SUM/MXR change between a load before and after the CSR op under Sv39 (context recompute).
- M mode and U mode (U must stay on the ordinary path and trap).
- Debug triggers armed by the CSR op are impossible here (`tdata*` not inlined), but `turbo_ctx`
  returning `None` must still leave the loop.

## Verification log

### 2026-11-29 — worker — cancelled (measured no gain; change reverted)

Commit `989091c5c` (inline `Hart::turbo_step` arms) was EQUIVALENT on the warm desktop at 2 B
instructions (`evidence/e4-t40c10/turbo-equivalence-units.log`: fnv64 `45559d4d1d274649`, state
`558c3f8d…f0cc18`; turbo entries 9.46 M → 2.56 M, ops per entry 211 → 782;
`decoded-cache-equivalence-units.log` CACHE-INDEPENDENT; `tests.log` all pass), but in the browser it
was slower with units off: interleaved A/B against the E4-T40c9 bundle, clicks 179/179 ms vs 172/172,
`node -e` 1.27–1.33 s vs 1.18–1.19 s at identical instruction counts (Node 143 vs 149 MIPS). A build
with the arms present but disabled (`black_box(false)`) was equally slow, so the cost is the extra code
in the hot loop (the wasm grew 13 KB), not the behaviour.

A second design kept the hot path untouched and continued the turbo loop only in the ordinary-executor
branch after such a CSR op (wasm +1.2 KB). Equivalence test and both sabotages held, but the browser
showed no gain: units off clicks 172/175.5 vs 170.5/169.8 ms, `node -e` 1.21/1.24 vs 1.21/1.18 s; units
on (`pages=2048`) clicks 16–25 196/196 vs 196/190 ms, `node -e` 1.03/1.01 vs 1.05/1.03 s. Turbo-loop
exits are cheap in the browser; they are not what makes clicks slow. Both core changes are reverted;
the diagnostics stay (browser `compileMs`, per-click unit counter deltas in `desktop-latency.mjs`).

Finding kept for E4-T40c7: per click in steady state units retire 93% of instructions (≈18 M of 19.5 M)
in ≈160 K calls with ≈100 K bails and ≈25 compiles (≈7 ms compile), yet clicks are not faster than the
interpreter — the per-instruction speed of unit code in V8 is the question to answer next.
