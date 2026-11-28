---
id: E4-T40c2
epic: 4
title: Page-unit compiler — one wasm function per hot guest code page, differential-tested natively
priority: 0.387691
status: implemented
depends_on: [E4-T40c1]
estimate: S
risk: high
capstone: false
---

## Boundary

`crates/jit-translate` (or a new module beside it): translate the decoded blocks of one physical code page
into one wasm function that dispatches by entry offset (`br_table`), follows in-page branches and fall-throughs
inside the function, checks the retire budget/horizon at block entries, re-validates the page's fetch-TLB entry
at each in-page block entry, and returns `retired | exit reason | next pc` on anything it does not handle (the
interpreter runs it). The machine state contract is E4-T40c's prototype's (`turbo_jit.rs`): registers, PC, fast
TLB, RAM and the dirty/code-page bitmaps in place, nothing copied.

## Deterministic acceptance

Native differential tests: for generated and recorded block sets, executing the compiled page function (in the
native wasm runtime the JIT tests already use) and interpreting the same instructions give identical register,
memory and retired-count results, including SMC inside the page, a TLB change between entries, and budget exits.

## Verification log

### 2026-11-28 — worker — implemented (claim)

Commit `71a338003` (on `fdff8d585`, the page-visit diagnostic). Commands, at that head:

    cargo test -p wasm-vm-jit-translate --test page_unit --release -- --nocapture --test-threads 1
    cargo test -p wasm-vm-jit-translate --release            # all jit-translate suites
    cargo clippy -p wasm-vm-jit-translate --all-targets --release -- -D warnings
    cargo clippy -p wasm-vm-core --lib --release -- -D warnings
    cargo test -p wasm-vm-core --lib --release               # 511 pass; gpu_transfer_full_frame_native_budget
                                                             # is a wall-clock budget that also fails without
                                                             # this change under load, passes alone
    cargo build --target wasm32-unknown-unknown -p wasm-vm-core -p wasm-vm-jit-translate --release

Evidence: `evidence/e4-t40c2/page-unit-tests.log` (6 passed, with the per-test tallies).

What it is. `jit_translate::page_unit::compile_page(frame, blocks, layout)` builds one module per physical
page whose `run(entry_offset, budget, horizon, load_ctx, store_ctx, pmp_rev, fetch_ctx) -> i64` works on the
machine in place through a `wasm_vm_core::turbo_jit::TurboLayout` and returns a packed `UnitExit`. Contract
in `crates/core/src/turbo_jit.rs`: whole blocks within the budget only; after the first block, the horizon
and the page's fetch-TLB entry (tag, stamp, PMP revision, maps to the unit's own frame; hit counted as
`enter_block` counts it) are checked at every block entry; in-page transfers stay in the unit; exits are
BOUNDARY / BAIL (block, op) / CODE_WRITE (block, op, frame in the exit cell). Caller hooks for c3:
`turbo_unit_entry`, `turbo_unit_inputs` (None with a trigger armed or a reservation live),
`turbo_unit_resume`, `turbo_unit_code_write`, `turbo_unit_boundary`, `turbo_unit_wrote_registers`,
`decoded_blocks_in_frame`.

What the recording demonstrates. `tests/page_unit.rs` builds machine B with every allocation in an arena
that *is* the units' wasm memory (a provider module defines it through the engine's memory creator; the test
asserts the memory's base is the arena), so the bytes under test are the browser's. At every block boundary
B calls a freshly compiled unit for its page; machine A interprets exactly the retired count; then
registers, PC, all RAM, TLB hits and the dirty-page set (pages cleared by a committed epoch before each call)
are compared. Tallies: generated programs (60 seeds × M-mode, S-mode/Sv39, aliased VA) — 1,453 calls,
234,861 instructions, up to 3,821 per call; compiled C (`fixtures/page_unit_c`, gcc -O2 rv64gc, four
pages, switch jump table in .rodata) — 433 calls, 739,120 instructions, up to 71,068 per call, units ran
in all four pages; bails (fence, counter read, misaligned, TLB misses), code-page stores with invalidation,
sfence.vma between entries, budgets 1..40 and horizons 0..29 all exercised and asserted to occur.
Sabotage: dropping the fetch-hit count, making SRAIW logical, skipping the dirty mark, skipping the
code-filter test, and returning 0 for a divide by zero each fail the suite (the dirty-mark one only after
the per-call epoch was added; it was missed before).

Not in scope here: the turbo loop does not call units yet (c3); no browser change (c4).
