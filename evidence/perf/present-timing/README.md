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

## Where a click goes (hot-PC profile of 10 clicks, per-process maps)

Chrome's processes are about 85 % of the samples (Chrome's own text about half; zygote children share
mappings, so they cannot be told apart), the kernel about 12 %. In sway, the hot code is libc's aligned
word copy under memcpy (about 5 M instructions per click): wlroots 0.17 copying each committed wl_shm
buffer's damage into its pixman texture.

Chrome's protocol log over two clicks (`WAYLAND_DEBUG=client`, session restarted in the browser):

1. button repaint, `damage_buffer(32, 471, 143, 54)`
2. result, `damage_buffer(32, 196, 262, 329)`, about 46 ms (guest) later
3. `set_title("Replay RISC-V PASS #N")` about 230 ms after the press, then a whole-window commit,
   `damage_buffer(0, 0, 789, 773)` (2.4 MB for sway to copy, and its title bar redrawn).

The page itself (`tools/chromium/guest/smoke.html`) compiles and instantiates a WebAssembly module, draws to and
reads back a canvas, and lays out the JSON result on every click. The result frame comes before the title
repaint, so the click's critical path is Chrome's own execution (about 15.7 M instructions before the result
present); the generic lever is guest execution speed (E4-T40c2..c4).
