---
id: E4-T40c5
epic: 4
title: Page units keep registers, translations and bookkeeping in locals for the whole call
priority: 0.3876925
status: implemented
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

### 2026-11-29 — worker — implemented (claim)

Commit `3047e3749` (the change); head `a0801c60c` (a rustfmt-only commit to E4-T40c4's browser host on top).
Release CLI built after the head (`evidence/e4-t40c5/turbo-equivalence-units.log` records head and binary time).

- `UNITS=256 IMAGE=target/e5-t46/image-sway2/replay-desktop.ext4 bash tools/perf/turbo-equivalence.sh 2000000000`
  — EQUIVALENT: ordinary, turbo and units runs all `trace retired=1999791837`, `state sha256=13965c3c…63db63`;
  units retired 81.3 %.
- `evidence/e4-t40c5/tests.log` — `cargo test -p wasm-vm-jit-translate --release` (incl. the E4-T40c2 differential
  suite, 12 tests with the new `unit_code_size_on_the_recorded_block_set`), `cargo test -p wasm-vm-jit-runtime
  --release` (incl. page_units, e4_t40c3_verifier_invalidation, e4_t40c3_verifier_sink_gate): 46 suites ok;
  `make test-riscv` exit 0. fmt and clippy (core --lib, jit-translate/jit-runtime --all-targets, cli --bins, wasm on
  wasm32) clean.
- Code size on the recorded block set (compiled C, its four code pages): 92.6 bytes per compiled op (178 before).

What changed: see the Boundary. Every exit is now `exit_pc`/`exit_code` + `br` to the shared tail (registers in the
written set, `tlb.hits += hits`, `pc`), so a bail leaves registers exactly as before the op (locals hold the
state after ops `0..op`). The probe is a module function `(vpn, ctx, pmp_rev, kind) -> (ok, ram_add, arch)` that
also requires the entry's page to lie wholly in RAM (a fast entry only ever covers a RAM page); per access, the
cached page's offset and hit flag. Browser effect (E4-T40c4's measurement, same bundle): clicks with units went from
482–3,258 ms to 355–957 ms — still slower than the interpreter until E4-T40c6.
