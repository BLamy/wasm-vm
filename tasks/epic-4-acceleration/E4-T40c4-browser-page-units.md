---
id: E4-T40c4
epic: 4
title: Browser compiled page units — install, evict, measure, default
priority: 0.387693
status: blocked
blocked_on: E4-T40c6 (units must chain across pages; per-call overhead makes them slower than the interpreter in the browser)
depends_on: [E4-T40c3, E4-T40c6]
estimate: S
risk: high
capstone: false
---

## Boundary

`crates/wasm`: compile a page unit once the page is hot (thousands of entries), one module per page,
installed in the Rust module's function table; bounded count with eviction; `?pages=0` turns it off.
`web/main.js`: on by default for the Replay desktop only if faster.

## Deterministic acceptance

Same bundle, interleaved: click result, key echo and node -e faster than the interpreter by a stated margin;
idle not worse; online acceptance passes; the browser on/off state digest comparison matches.

## Verification log

### 2026-11-29 — worker — blocked (measured slower than the interpreter)

The browser host is written (`crates/wasm/src/page_units.rs`: compile with `WebAssembly.Module`, instantiate
against the Rust module's memory, install `run` in the Rust module's own table — `crates/wasm-web/build.rs`
links `--growable-table` — and call it with `call_indirect`; `enablePageUnits(threshold)` /
`pageUnitStats()` on the Linux machine; `?pages=N` on the page, off by default). Units engage on the
Replay desktop, and they are slower than the interpreter:

Repro (same bundle, web/dist served on 8125, sway2 generation-5 image):

    node tools/perf/desktop-latency.mjs --url http://127.0.0.1:8125 --app /app.html "--query=&net=0&pages=2048" --scenarios click --n 10
    node tools/perf/desktop-latency.mjs --url http://127.0.0.1:8125 --app /app.html "--query=&net=0" --scenarios click --n 10

Click result with units 355–957 ms (clicks 7–10: 355–426 ms, 44–53 MIPS) against 230–337 ms (74 MIPS) without,
even after the in-call caching rewrite of E4-T40c5 (before it: 482–3,258 ms, 24–43 MIPS). A CPU profile of the
worker over 8 clicks with names (`evidence/e4-t40c4/profile-units-named-top.txt`; 11.3 M unit calls,
329 M instructions through units, 92 % of the guest's): units 2,828 ms (8.6 ns per instruction), the turbo loop's
call site 791 ms and the call 458 ms (about 110 ns per call). A call retires 29 instructions on average — a
visit to a 4 KiB page is short (E4-T40c2: 19 instructions per page visit on the native desktop run) — so the
per-call costs (Rust side, the unit's register preload/writeback and dispatch) outweigh the gain. V8 tiering
is not the limit: `--js-flags=--no-liftoff` is far slower (TurboFan compile of 1,800 page functions), and an
earlier tier-up (`--wasm-tiering-budget=20000`) changes clicks by under 10 %.

Unblocked by E4-T40c6: a unit that leaves its page continues in the next page's unit inside wasm, so one
call from Rust runs many page visits.
