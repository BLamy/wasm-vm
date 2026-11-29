---
id: E5-T47
epic: 5
title: Replay desktop kernel without the defconfig's debugging (generation 6)
priority: 0.3812
status: verified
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

Commit `cc08044f5` (kernel build plumbing in `c788209f7`: `tools/build-kernel.sh` KOUT/KFRAGMENT2,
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

### 2026-11-29 — verifier (fresh session) — VERDICT: verified

Evidence under `evidence/e5-t47/verifier/`. Host rr waived (2026-09-01 policy). Kernel Image rebuild from scratch
skipped (~1 h); config reproduction and the build container's outputs checked instead.

- P1 kernel config — HELD. Predicted: diff vs `releases/kernel/6.6.63/config` limited to the ten fragment options
  plus Kconfig dependents, no security/fs/virtio/cgroup change. Observed `diff` of the two configs: the ten options
  now unset, plus DEBUG_PAGEALLOC_ENABLE_DEFAULT, SLUB_DEBUG_ON, DEBUG_VM_{IRQSOFF,MAPLE_TREE,RB,PGFLAGS} gone with
  their parents, PREEMPT_COUNT gone (selected by DEBUG_ATOMIC_SLEEP), STACKDEPOT gone (SLUB_DEBUG/DEBUG_PAGEALLOC),
  UNINLINE_SPIN_UNLOCK -> INLINE_{SPIN_UNLOCK_IRQ,READ_UNLOCK*,WRITE_UNLOCK*} (DEBUG_SPINLOCK). Nothing else.
  `grep -c '=m'` = 0; `shasum -a 256 -c SHA256SUMS` OK for Image/System.map/config. The container
  `wasm-vm-kbuild-nodebug` holds `/build/linux-6.6.63/arch/riscv/boot/Image` sha `fac5d459…7939e`, `.config`
  `4f4508cf…71f1`, System.map `0815e5fb…dc94` (identical to the committed files); banner `6.6.63 … #1 SMP Thu Nov 14 2024`.
  Reproduction (`config-repro.log`): fresh extract of the container's tarball (sha `d1054ab4…1835` = build-kernel.sh
  KSHA256), `make defconfig`, the script's exact `merge_config.sh -m .config wasm-vm.config extra.config`,
  `olddefconfig` → `.config` byte-identical to the committed config.
- P2 manifest — HELD. `web/artifacts-replay-desktop.json` kernel url/sha/size = the Image (24128000 bytes);
  bootSnapshot url/sha256/size/uncompressedSize/uncompressedSha256/identity equal `evidence/e5-t47/capture/snapshot.json`
  field-for-field; `releases/boot-snapshot/replay-desktop-ready-ee2197b68dd2.snap.gz` sha256 `ee2197b6…bedaa`, 134814844
  bytes, gunzip 354480556 bytes sha `ae439668…d671`; identity.kernelSha256 = Image sha. Against `c788209f7`'s manifest only
  `kernel`, `bootSnapshot` and `generated` differ (chunkManifest/wholeImage unchanged). alpine/node-alpine/default
  manifests still name `releases/kernel/6.6.63/Image` (omarchy keeps its own pre-existing kernel; untouched).
  `web/dist` copy identical; `tools/validate-deploy-artifacts.py --reject-remote` accepts it.
- P3 browser acceptance — HELD. Port 8125 serves a manifest byte-identical to `web/artifacts-replay-desktop.json`.
  `node tools/verify/e5-t43f-replay-desktop-online.mjs online off` (`online.log`, `online/`): online PASS (lease
  10.0.2.15, Chrome loaded Example Domain in 24.2 s, Node fetch `E5T43F_02DBC426 200`, no console errors), off PASS.
  Independent fetch log (`gen6-fetches.log`, service workers blocked): the page fetched
  `releases/kernel/6.6.63-nodebug/Image` and `replay-desktop-ready-ee2197b68dd2.snap.gz`, desktop ready in 3.4 s (warm
  resume); the generation-5 control (`gen5-fetches.log`) fetched `6.6.63/Image` and `…87508a394556.snap.gz`.
- P4 latency — HELD. Predicted node -e at least 3 % faster, click/key echo medians within the per-run spread.
  Gen 5 = copy of web/dist with `c788209f7`'s manifest on 8150, gen 6 = 8125, interleaved 5,6,5,6, n=6
  (`compare/gen{5,6}-{1,2}.json`). Medians gen5-1 / gen5-2 / gen6-1 / gen6-2: node promptMs 1315.6 / 1312.7 /
  1241.1 / 1241.3 (-5.6 %; gen 6 max 1259 vs gen 5 medians 1313-1316); click resultMs 206.3 / 202.2 / 196.2 / 203.8;
  click presentResultMs 175.9 / 175.4 / 175.9 / 178.0 (+1.3 % on one run, inside per-run min-max 158-262); type
  presentEchoMs 16.5 / 17.1 / 15.1 / 15.7. Only console error each run: one 404 resource (favicon class). gen5-1
  overlapped a ~1 min config reproduction in colima; gen5-2 (clean) agrees with it within 0.3 %.
- P5 novel attack (debug-dependent guest behaviour) — HELD. Boot log `evidence/e5-t47/capture/native-capture.log`
  vs `evidence/e5-t46/capture/native-capture.log` (timestamps stripped): no new warning/BUG/oops/trace lines; differences
  are kernel size, uptimes, serial-echo interleaving and snapshot size; Chrome smoke page passes, renderer sandbox
  `NoNewPrivs=1 Seccomp=2`. `git grep` over tools/web/crates/configs finds no consumer of interfaces that depend on the
  removed options (slabinfo, sched_debug, debugfs sched, slub_debug, page_owner, /sys/kernel/slab, lockdep).
  Shipped snapshot bootargs equal `web/main.js` REPLAY_DESKTOP_BOOTARGS.
- COVERAGE — `tools/build-replay-desktop-snapshot.sh` REPLAY_DESKTOP_APPEND: executed by the dropped nomemcg capture
  (`capture-nomemcg/snapshot.json` bootargs end `cgroup_disable=memory`); default path executed by the shipped capture.
  `tools/build-kernel.sh` KOUT/KFRAGMENT2: never run end-to-end by the worker (manual colima container). Waived: build
  plumbing, not runtime; its config-merge command was reproduced byte-identically above and the artifact is checked
  directly. Follow-up (not a refutation): one end-to-end `KOUT=… KFRAGMENT2=… bash tools/build-kernel.sh` run on a
  Docker context whose bind mounts work. Cosmetic: `capture/snapshot.json` carries `"task": "E5-T46"` (script label).
- SUITE: discard — the acceptance commands are already the repo's verify/perf tools; the reproduction is a one-off.
