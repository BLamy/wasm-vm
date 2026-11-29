---
id: E4-T40c9
epic: 4
title: Page units compile AMOs (AMO*.W / AMO*.D) instead of bailing
priority: 0.38769294
status: in-progress
depends_on: [E4-T40c8]
estimate: S
risk: high
capstone: false
---

## Why

On the warm desktop the page units' largest bail class is atomics (896 K of 2.37 M bails at 300 M
instructions, units at 256): every AMO ends the compiled run and hands control back to the interpreter.
Even fully warm, units lose on clicks (clicks 21–30: 200 ms present with units, 170 ms without), and
bails (6.4 M) outnumber boundary exits (3.9 M). LR/SC stay bails.

## Boundary

`jit_translate::page_unit` compiles `Instr::AmoW` / `Instr::AmoD` (all nine ops, any aq/rl) exactly as
`Hart::execute` performs them on a fast-TLB hit: the access is translated through the store fast entry
(alignment bail, one hit, as `xlate_amo`), the write half counts a second hit (`cstore`), the old value is
loaded, `op(old, x[rs2])` is stored (word ops compare in 32 bits), `rd` gets the old value (sign-extended for
`.W`), and the store marks the dirty page and is tested against the code filter like any store. A unit only
runs with no LR/SC reservation live (existing contract), so the reservation needs no handling.

## Deterministic acceptance

- `cargo test -p wasm-vm-jit-translate --release --test page_unit`: the random differential generator emits
  AMOs (9 ops x W/D x aq/rl) at the data-page bases; all modes match the interpreter. Sabotage: swapping one
  comparison (AMOMIN.W -> gt) must fail `generated_pages_match_the_interpreter_in_every_mode`.
- jit-runtime page-unit suites pass.
- `UNITS=256 tools/perf/turbo-equivalence.sh` and `decoded-cache-equivalence.sh` on the warm desktop at 2 B
  instructions: EQUIVALENT; unit bails fall versus E4-T40c8's 13.0 M.
- Browser: steady-state click comparison, interpreter vs `pages=2048`, 30 clicks each (reported; the default
  stays off until E4-T40c4).

## Adversarial verification

- Hit accounting: an AMO counts two fast-TLB hits in the interpreter; a unit counting one (or three) diverges
  in the arch counters — check `hits` in the differential.
- `rd == rs1` / `rd == rs2` / `rd == x0`: the operands must be read before `rd` is written.
- Word ops: upper half of the stored word is not written; MIN/MAX use signed 32-bit compares, MINU/MAXU
  unsigned 32-bit; result sign-extended into rd.
- AMO to a code page: CODE_WRITE exit after the op with rd already written.
- Misaligned AMO and non-RAM / translation miss: bail before the op, interpreter traps/walks.

## Verification log
