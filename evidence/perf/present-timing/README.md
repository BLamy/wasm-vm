# Key echo and click: present time vs. probe time (generation 5, 2026-11-28)

`tools/perf/desktop-latency.mjs` now records, per trial, when the frame that changed the watched region
reached the visible canvas (`presentation.present` / `presentNow`), next to the time its per-frame hash
probe first saw the change.

| scenario | probe (median) | present (median) | instructions |
|---|---|---|---|
| key echo (foot) | 46.6 ms | 15.6 ms | about 6 M per trial window |
| click (Chrome "Run again") | 194 ms | 171 ms | about 20.7 M |

The key echo reaches the canvas in about 15 ms. The other ~30 ms of the old echo figure is the probe:
it hashes 12 canvas regions (drawImage + getImageData) on every animation frame, so it sees a change one
or two frames late. A click is genuinely about 170 ms of guest work.

Hot-PC profile of 30 steady-state keystrokes (after one warm-up key): foot 2.6 % of samples, the guest
kernel's idle path most of the rest. The first key after a focus change makes sway send a fresh
`wl_keyboard.keymap` to every client and foot and Chrome recompile it (libxkbcommon parse/lex, about a
third of a 30-key window that includes it); steady-state keys do not (WAYLAND_DEBUG foot: 2 keymap events
over a click and 5 keys).

Source: `gen5-click-type.json` (`--scenarios click,type --n 8`, `--query=&net=0`, web/dist at
`ee054e889`, image `0f83b665daea`).
