---
id: E4-T40c8
epic: 4
title: FENCE retires inline in the turbo loop and inside page units
priority: 0.38769295
status: implemented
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

### 2026-11-29 — worker — implemented (claim)

Commit `a31d44696`. (The release CLI used for the logs was built from the identical tree just before the commit;
the commit added only these files.)

- `evidence/e4-t40c8/turbo-equivalence-units.log` — warm desktop (generation 6 manifest), 2 B instructions:
  turbo and ordinary record-based evidence identical (`trace fnv64=45559d4d1d274649`), units match (state digest
  `558c3f8d…f0cc18`); EQUIVALENT. Turbo entries 9,459,220 (15,868,295 before the change on generation 5's run),
  ops per entry 211.4 (126.0); unit calls 44.8 M (51.0 M), bails 13.0 M (14.7 M).
- `evidence/e4-t40c8/decoded-cache-equivalence-units.log` — EQUIVALENT at 4096 / 16384 / 262144, CACHE-INDEPENDENT.
- `evidence/e4-t40c8/tests-pre.log` — core lib 511 + the wall-clock `gpu_transfer_full_frame_native_budget` (flaky
  under load, unrelated), jit-translate and jit-runtime all pass. fmt and clippy clean.
- Browser (same artifacts; old bundle on 8142 vs new on 8125, interleaved, `evidence/e4-t40c8/*-1.json`, `*-2.json`):
  with units off the change is neutral (click 195–203 vs 197–202 ms, node -e 1.20–1.23 s both); with units on
  (`pages=2048`) node -e 0.98–1.05 s (units help Node) while clicks in the first 8 trials are 337–342 ms (units still
  cost clicks — E4-T40c7).
