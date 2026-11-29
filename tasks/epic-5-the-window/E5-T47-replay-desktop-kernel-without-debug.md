---
id: E5-T47
epic: 5
title: Replay desktop kernel without the defconfig's debugging (generation 6)
priority: 0.3812
status: in-progress
depends_on: [E5-T46]
estimate: S
risk: high
capstone: false
---

## Why

The guest kernel (`releases/kernel/6.6.63`, RISC-V defconfig + `configs/wasm-vm.config`) runs with DEBUG_VM,
DEBUG_SPINLOCK, DEBUG_MUTEXES, DEBUG_RWSEMS, DEBUG_ATOMIC_SLEEP, DEBUG_LIST, DEBUG_SG, SLUB_DEBUG, SCHED_DEBUG
and DEBUG_PAGEALLOC compiled in. `node -e` on the desktop is about 192 M guest instructions, most of them kernel
(page faults, LRU and memcg accounting, list and lock debugging show in the hot-PC profile).

## Boundary

A second kernel artifact, `releases/kernel/6.6.63-nodebug` (`configs/wasm-vm-nodebug.config` merged after
`wasm-vm.config`), used only by the Replay desktop: the desktop manifest's kernel, a new warm snapshot
(generation 6) captured with it, `web/roadmap.js`. Other guests keep `6.6.63`.

## Deterministic acceptance

The desktop boots from the new snapshot in the browser (online acceptance `tools/verify/e5-t43f-replay-desktop-online.mjs`
passes), and `tools/perf/desktop-latency.mjs` (click, type, node; same bundle, generation 5 vs 6 interleaved)
shows `node -e` faster with no other scenario slower.

## Verification log
