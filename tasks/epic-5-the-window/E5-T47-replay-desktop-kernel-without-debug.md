---
id: E5-T47
epic: 5
title: Replay desktop kernel without the defconfig's debugging (generation 6)
priority: 0.3812
status: implemented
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

### 2026-11-29 — worker — implemented (claim)

Commit `cc08044f5` (kernel build plumbing in `1ccd…` "E5-T47 in progress": `tools/build-kernel.sh` KOUT/KFRAGMENT2,
`configs/wasm-vm-nodebug.config`).

- Kernel: `releases/kernel/6.6.63-nodebug/{Image,System.map,config,SHA256SUMS}` (Image sha256 `fac5d459…7939e`),
  built from the pinned 6.6.63 tarball: `make defconfig`, merge `configs/wasm-vm.config` then
  `configs/wasm-vm-nodebug.config`, `olddefconfig`, `make Image` (the KBUILD timestamp/version pins of
  build-kernel.sh), in a container on the colima context with the tarball and fragments copied in (the script's
  bind mounts do not reach the colima VM, and the orbstack build hung). The config has none of DEBUG_SPINLOCK,
  DEBUG_VM, DEBUG_LIST, SLUB_DEBUG, SCHED_DEBUG, DEBUG_PAGEALLOC, DEBUG_MUTEXES, DEBUG_ATOMIC_SLEEP set, and no
  `=m`. Only `web/artifacts-replay-desktop.json` names it.
- Snapshot: `KERNEL=releases/kernel/6.6.63-nodebug/Image bash tools/build-replay-desktop-snapshot.sh` (work and
  evidence under e5-t47) → `releases/boot-snapshot/replay-desktop-ready-ee2197b68dd2.snap.gz` (record
  `evidence/e5-t47/capture/snapshot.json`; same image `0f83b665daea`, disk unchanged by the capture).
- Online acceptance on the built web/dist (8125, the new manifest): `evidence/e5-t47/online/` — online, off,
  relay-down, sw all PASS (Chrome loaded example.com, Node fetch 200).
- Latency, same bundle, generation 5 (8125 before the switch) vs generation 6 (8142, web/dist with the gen-6
  manifest), interleaved, two rounds plus an earlier pair (`evidence/e5-t47/compare/`): node -e median
  1292.6 / 1287.4 / 1317.5 / 1285.9 ms (gen 5) vs 1226.4 / 1221.6 / 1245.1 / 1233.8 ms (gen 6), about 5 % faster;
  click 201–206 vs 193–213 ms, present-time key echo 16.9–19.3 vs 15.9–18.5 ms (unchanged within noise).
  A variant with `cgroup_disable=memory` (gen 6b) measured slower (click 234–244 ms, node 1353–1366 ms) and is not
  shipped.
