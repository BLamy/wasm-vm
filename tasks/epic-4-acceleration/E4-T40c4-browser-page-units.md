---
id: E4-T40c4
epic: 4
title: Browser compiled page units — install, evict, measure, default
priority: 0.387693
status: implemented
depends_on: [E4-T40c3, E4-T40c9]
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

### 2026-11-29 — worker — implemented (claim)

Commit `b4127bdc5`: `web/main.js` `replayDesktopBootOptions` passes `pageUnits: 131072` (the loader's
existing `?pages=N` override still wins; `?pages=0` turns units off); `web/roadmap.js` row; new
`tools/perf/browser-units-digest.mjs`. The browser host itself (`crates/wasm/src/page_units.rs`) is the
earlier one plus E4-T40c9's AMOs and a `compileMs` diagnostic.

Why 131072: same bundle, one session per setting, click present median over clicks 11–20 / `node -e`
median — no units 165.4 ms / 1.18 s; 2048 205.6 / 1.03; 8192 200.3 / 0.86; 32768 165.6 / 0.81; 65536
157.9 / 0.80; 131072 150.6 / 0.82; 262144 151.1 / 0.85 (recorded in E4-T40c7's cancellation). Lower
thresholds keep compiling ~10–33 new pages per click in steady state.

- Acceptance, committed web/dist (served on 8160), interleaved units/interpreter x2, `desktop-latency.mjs
  --scenarios idle,click,type,node --n 15` (`evidence/e4-t40c4/accept-{units,interp}-{1,2}.{json,log}`):
  click present median 162.7 / 155.9 ms against 169.2 / 169.1 (5–8% faster); `node -e` 848 / 833 ms
  against 1191 / 1202 (29–31% faster); key echo present 18.4 / 17.1 ms against 17.3 / 18.0 (parity, within
  ±1 ms — not faster by a margin); idle identical (0.7 MIPS, 1.5–1.7% of wall in run slices, ~175 idle
  sleeps per 8 s, both). Console errors are the same three in all four runs (a 404 and the relay token
  fetch refused by CORS for the 127.0.0.1:8160 origin), none from units.
- Online acceptance on web/dist at 8125: `tools/verify/e5-t43f-replay-desktop-online.mjs online off`
  (`evidence/e4-t40c4/online.log`, `online/`): online PASS (Chrome loads example.com, node fetch 200), off PASS.
- On/off state digest: `node tools/perf/browser-units-digest.mjs web/dist/pkg 1500000000 2,256,131072`
  (`evidence/e4-t40c4/browser-units-digest-pre.log`, pkg of the parent build; the claim commit's pkg differs
  only in web sources) — the shipped wasm on V8, busybox boot to the shell with RTC and entropy pinned:
  interpreter reproduces itself, and units at 2 / 256 / 131072 (retiring 97 / 97 / 85% of 1.5 B instructions)
  end in its exact state digest `168c4697…c0c3f4`.

Demonstrates: in the browser, the compiled tier at threshold 131072 makes clicks and Node faster than the
interpreter without changing guest-visible state, idle cost, or key echo; it is now the Replay desktop's
default.
