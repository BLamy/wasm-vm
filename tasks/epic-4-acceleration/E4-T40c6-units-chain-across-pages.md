---
id: E4-T40c6
epic: 4
title: Page units continue in the next page's unit inside wasm
priority: 0.3876928
status: implemented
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
