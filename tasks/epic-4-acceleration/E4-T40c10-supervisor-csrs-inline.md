---
id: E4-T40c10
epic: 4
title: sstatus / sie / sscratch CSR ops retire inline in the turbo loop
priority: 0.38769293
status: in-progress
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
