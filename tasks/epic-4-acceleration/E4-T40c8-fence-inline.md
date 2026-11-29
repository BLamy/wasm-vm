---
id: E4-T40c8
epic: 4
title: FENCE retires inline in the turbo loop and inside page units
priority: 0.38769295
status: in-progress
depends_on: [E4-T40c6]
estimate: S
risk: high
capstone: false
---

## Why

On the warm desktop (300 M instructions, units at 256), page units bailed 2.37 M times: atomics 896 K, CSR
accesses 620 K, FENCE 444 K. FENCE retires as a no-op in `Hart::execute` (one in-order hart), yet the turbo loop
hands it to the ordinary executor, and as a block terminator that ends the turbo run (back to the run loop) and
ends a unit's call.

## Boundary

`Hart::turbo_step` completes FENCE (not FENCE.I) inline — the PC advances, nothing else changes, exactly as
`execute` — and `jit_translate::page_unit` compiles it as the end of its block (continue at the next address).

## Deterministic acceptance

`tools/perf/turbo-equivalence.sh` (turbo vs ordinary, record-based evidence identical) and with `UNITS=256`, and
`decoded-cache-equivalence.sh`, on the warm desktop at 2 B instructions; the core turbo equivalence suite and
the compiled-tier suites pass; fewer unit bails and turbo exits per instruction.

## Verification log
