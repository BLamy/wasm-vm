---
id: E4-T40c5
epic: 4
title: Page units keep registers, translations and bookkeeping in locals for the whole call
priority: 0.3876925
status: in-progress
depends_on: [E4-T40c3]
estimate: S
risk: high
capstone: false
---

## Boundary

`crates/jit-translate/src/page_unit.rs` (the unit's external contract, `wasm_vm_core::turbo_jit`, is
unchanged), and the turbo loop's per-call work in `crates/core/src/turbo_units.rs` / `turbo.rs`: a lookup returns
only the unit's handle (the block a bail or code write names is fetched then), and each call compares a small
layout key (RAM, the dirty bitmap, code-write tracking) instead of computing the whole layout. Within one call nothing a unit runs can change the fast TLB, the PMP revision, the code filter or
clear a dirty bit, so the unit loads the registers it uses at entry and stores the written ones at one shared
exit; accumulates TLB hits in a local; caches, for loads and for stores, the last page translated (a probe is a
call to one shared function per module); checks the page's fetch entry once; and skips re-marking the last dirty
page and re-testing the last frame the code filter cleared. Every exit branches to the shared tail.

## Deterministic acceptance

The E4-T40c2 differential suite (`cargo test -p wasm-vm-jit-translate --test page_unit --release`) and the
E4-T40c3 integration suites (`cargo test -p wasm-vm-jit-runtime --release --test page_units
--test e4_t40c3_verifier_invalidation --test e4_t40c3_verifier_sink_gate`) pass; the warm-desktop
`UNITS=256 tools/perf/turbo-equivalence.sh` stays EQUIVALENT; code size per compiled op is reported (the recorded
block set: 178 bytes/op before).

## Verification log
