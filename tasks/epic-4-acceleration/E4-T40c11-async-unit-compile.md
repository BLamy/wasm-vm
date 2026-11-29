---
id: E4-T40c11
epic: 4
title: Browser page units compile off the emulator thread (WebAssembly.compile)
priority: 0.38769292
status: cancelled
depends_on: [E4-T40c4]
estimate: S
risk: high
capstone: false
---

## Why

With units on by default (E4-T40c4, threshold 131072), clicks in which no page compiles settle at about
136 ms, and clicks in which a few do at 155–178 ms. The browser host compiles synchronously with
`new WebAssembly.Module`, and V8 compiles the unit's function lazily on its first call, both on the
emulator's worker thread: measured per click at threshold 2048, about 10 ms of `Module` construction and
about 20 ms inside first calls (a scratch first-call timer).

## Boundary

`crates/wasm/src/page_units.rs`: `compile` emits the unit and starts `WebAssembly.compile` (V8 compiles
on background threads) instead of compiling synchronously, and declines for now; a later request for the
same page, once the promise has resolved, emits the unit again and installs the compiled module only if
its bytes are identical (otherwise the stale module is dropped and compilation restarts).
`crates/core/src/turbo_units.rs`: a new `PageUnitHost::pending(frame)` (default `false`, so the native
wasmtime host is unchanged) lets a page whose module is still compiling retry after a short count instead
of counting to the threshold again. Guest-visible behaviour cannot change: which units exist never affects
machine state (E4-T40c2/c3 equivalence), only when they take over.

## Deterministic acceptance

- jit-translate / jit-runtime page-unit suites and the core turbo suite pass (core change: one trait
  method and the decline path).
- `node tools/perf/browser-units-digest.mjs` on the built bundle: EQUIVALENT (async installation under V8,
  interpreter reproduces itself, units engaged).
- Browser, same bundle vs the E4-T40c4 bundle, interleaved: click present median lower by a stated margin,
  `node -e` and key echo not worse, idle not worse; zero new console errors.

## Adversarial verification

- A module that finishes compiling after its page was invalidated (code write, block-cache flush, layout
  change) must not be installed: the byte comparison must catch it.
- A rejected compile promise must not wedge the page (it retries or stays interpreted).
- Units released / epoch changes while compiles are in flight.

## Verification log

### 2026-11-29 — worker — cancelled (no measurable gain; not committed)

Implemented and measured, not committed: `WebAssembly.compile` off-thread with a byte-identical install
check and a `PageUnitHost::pending` retry hint. `browser-units-digest.mjs` (made to yield between chunks)
stayed EQUIVALENT at 1.5 B (thresholds 2 / 256 / 131072). Browser, interleaved against the E4-T40c4
bundle: clicks 155.9 / 156.6 ms vs 158.9 / 153.0, `node -e` 831 / 823 vs 837 / 821 ms, key echo equal —
no gain at the default threshold, where only ~3 pages compile per click. Nor did it rescue lower
thresholds (async bundle: 2048 215 ms, 8192 203, 32768 174, 131072 151), and a fast V8 tier-up
(`--wasm-tiering-budget=1000`) changed nothing (8192 201 ms, 131072 151.5), so neither compile stalls
nor baseline-tier code are what makes warm-page units slow. Reverted.
