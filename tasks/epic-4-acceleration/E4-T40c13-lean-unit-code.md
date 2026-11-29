---
id: E4-T40c13
epic: 4
title: Leaner page-unit code (fewer live locals per function) so warm pages pay off
priority: 0.3876929
status: pending
depends_on: [E4-T40c12]
estimate: M
risk: high
capstone: false
---

## Why (measured 2026-11-29, browser, Replay desktop, units on)

- At the default threshold (131072) units retire ~70% of a click's instructions at ~480 MIPS; the ~30%
  still interpreted costs about twice as much time (named profile: turbo loop 961 ms vs units 482 ms over
  8 clicks, 360 M instructions).
- Compiling warmer pages loses: at 16384 units retire 316 M instead of 250 M of the same work, but unit
  time rises from 523 ms to 1,348 ms — the extra pages run at ~80 MIPS, slower than the interpreter.
  Not compile stalls (async `WebAssembly.compile`, E4-T40c11: no gain), not V8 tier-up budget
  (`--wasm-tiering-budget=1000`: no change), not eager TurboFan (`--no-liftoff --no-wasm-lazy-compilation`:
  far worse).
- Units call the shared translation probe 80 (131072) to 128 (16384) times per 1,000 instructions, but
  a second cached translation per access kind (more locals and code per access) made clicks ~6 ms and
  `node -e` ~30 ms slower: per-function size and live locals cost more than the probe calls they save.

## Boundary (to be split into S tasks before starting)

Emit units whose functions keep far fewer values live: load guest registers per block (or per run of
blocks) instead of the whole page's used set at entry, write back only at exits that need it, and
shrink per-op emission (code-size test: 92.6 bytes/op today). Measure warm-page unit MIPS and click
latency at thresholds 16384–131072 after each step.

## Deterministic acceptance

E4-T40c2/c3/c5/c6/c9/c12 suites and the desktop equivalence scripts stay EQUIVALENT; the browser digest
differential matches; in the browser, a threshold below 131072 beats 131072 on clicks by a stated margin.

## Verification log
