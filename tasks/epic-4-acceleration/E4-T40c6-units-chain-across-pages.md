---
id: E4-T40c6
epic: 4
title: Page units continue in the next page's unit inside wasm
priority: 0.3876928
status: in-progress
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
