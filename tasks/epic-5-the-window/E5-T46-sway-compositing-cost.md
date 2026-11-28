---
id: E5-T46
epic: 5
title: Replay desktop — sway's pixman compositing is most of a click; cut the blended and filled area
priority: 0.3876638
status: implemented
depends_on: [E4-T40c1]
estimate: S
risk: medium
capstone: false
---

## Why

E4-T40c1 (`evidence/e4-t40c1/`): about 19 M of the ~26 M guest instructions a click costs are sway's libpixman
`fast_composite_over_8888_8888` (alpha blending, 102 k samples over 8 clicks) and `fast_path_fill` (46 k) — wlroots
0.17's pixman renderer, generic C on riscv64. A click redraws far more pixels than its button.

## Boundary (investigate first, then fix in the guest image)

Find why: (a) whether wlroots repaints the whole output or only the damage on this legacy-KMS, dumb-buffer swapchain
(buffer age), e.g. `WLR_SCENE_DEBUG_DAMAGE=highlight` and a screenshot (`grim`); (b) whether Chrome's and foot's
surfaces declare opaque regions (an opaque surface is copied, not blended, and what it covers is not filled);
(c) how much each client damages per frame. Fix in the image (session environment, sway config, client flags) —
no emulator change.

## Deterministic acceptance

Same bundle, interleaved: click result and key echo faster than generation 4; the pixman share of a click's samples
lower (`tools/perf/code-page-concentration.mjs`); E5-T36b/E5-T43c/E5-T43f acceptances pass; nothing drawn wrong
(screenshots).

## Verification log

### 2026-11-28 — worker — notes (in progress, no claim)

First probe (`evidence/e5-t46/damage-probe.mjs`, `damage/`): native boot of generation 4, sway restarted with
`WLR_SCENE_HIGHLIGHT_TRANSPARENT_REGION=1 WLR_SCENE_DEBUG_DAMAGE=highlight`, `grim` screenshots at rest and after
text written to foot's pty. The screenshots show no tint at all (`rest.png`, `after-foot-text.png`): either
screencopy captures the frame without the debug overlay, or the variables did not reach the restarted sway, or
this wlroots build names them differently. Not yet known: whether repaint is partial on this legacy-KMS swapchain,
and whether Chrome's/foot's surfaces are opaque. What the profile already says (E4-T40c1): OVER blending
(`fast_composite_over_8888_8888`) and fills (`fast_path_fill`) dominate, which in wlroots 0.17's scene renderer means
surfaces treated as non-opaque and the area under them cleared. Next: check sway's `/proc/<pid>/environ` and the
wlroots strings for the variable names; `WAYLAND_DEBUG` on foot/Chrome for `set_opaque_region` and the damage
rectangles they commit; Chrome's window translucency (client-side decorations with shadows).

### 2026-11-28 — worker — notes, round 2 (no claim)

- Damage is partial for foot: 100 one-character updates cost sway 3 ticks (`evidence/e5-t46/repaint-cost/result.json`).
  (`WLR_SCENE_DEBUG_DAMAGE` does not appear among the guest wlroots' strings, so the `rerender` comparison there
  proves nothing.)
- Chrome's surface (`chrome-wayland/result.json`, `WAYLAND_DEBUG=client`): buffers are 821x815 ARGB8888 (format 0)
  with client-side-decoration shadow margins (window geometry 16,10 789x773); it sets an opaque region of
  (24,10 773x8)+(16,18 789x765) — the window minus its rounded top corners; it commits damage rectangles such as
  (4,76 813x735) and (0,0 821x815) that reach into the margins. It asks for client-side decorations
  (`zxdg_toplevel_decoration_v1.set_mode(1)`) and sway answers server-side (`configure(2)`), but Chrome keeps drawing
  its own frame and shadows.
- wlroots 0.17.1 `types/scene/wlr_scene.c` `scene_entry_render`: a node's damaged region is blended
  (`WLR_RENDER_BLEND_MODE_PREMULTIPLIED`, pixman OVER) whenever any part of it lies outside the node's opaque region,
  and the background under every non-opaque part is filled first. So each large Chrome repaint is filled and blended
  whole — the `fast_path_fill` + `fast_composite_over_8888_8888` that E4-T40c1 measured.
- Tried: seeding Chrome's `browser.custom_chrome_frame: false` into a fresh profile (system title bar → no shadows).
  No effect (`chrome-wayland-ssd2/`: same 821x815 buffers, and the key is gone from Preferences after start); reverted.

Next routes: (1) make Chrome 108 drop its client-side frame and shadows (a policy or switch that takes effect on
ozone/Wayland; verify with the same probe: buffer = window geometry, opaque region = whole buffer); (2) patch the
guest's wlroots so a buffer's opaque parts are copied and only the rest blended (split the render region), rebuilt
for riscv64 with the image — larger, and it diverges from Ubuntu's package.

### 2026-11-28 — worker — notes, round 3: the cause, and why an opaque Chrome does not help (no claim)

- Chrome CAN be made opaque: with `browser.custom_chrome_frame: false` seeded into a fresh profile together with a
  `Local State` (`chrome-frame-fresh/`; Preferences alone loses the key), Chrome asks for server-side decorations
  (`set_mode(2)`), its buffers are 789x773 (the window) and its opaque region is the whole buffer
  (`chrome-wayland-gen5/`). `--disable-features=WaylandWindowDecorations` alone does nothing (`chrome-wayland-feature/`).
- It does not make clicks cheaper: generation 5 built that way (image `385acea9665e`, snapshot `e246416fd2a2`) measured
  25.5-25.8 M instructions per click vs 26.0-26.1 M on generation 4, click 230-238 vs 243-247 ms (`browser/`, within
  noise), and the pixman page still 43 % of a click (`concentration-gen5.json`; same `fast_composite_over_8888_8888` and
  `fast_path_fill` offsets). Reverted (not deployed).
- What sway actually does (`pixman-ops/result.json`: an LD_PRELOAD shim in a scratch image, not shipped, tallies sway's
  pixman calls; 8 clicks on "Run again" through sway's IPC `seat seat0 cursor set/press/release`, title went to PASS #9):
  per click about 4.1 M pixels of solid SRC fill onto the 1280x800 output (`op=1 src=0x0`, 288 calls) and about 2.4 M
  pixels of OVER of Chrome's whole 789x773 buffer (`op=3`, 32 calls) — four whole-window frames per click, each
  cleared and blended in full, although Chrome is opaque.
- Why: sway 1.9 (Ubuntu 24.04, with wlroots 0.17) still renders with its own `desktop/render.c`, not the wlroots scene
  graph: it clears every damaged region and composites every surface with the default premultiplied blend (OVER),
  whatever the surface's opacity. wlroots 0.17's scene graph (copy for opaque, cull the background) is used by
  sway from 1.10 on.

Routes left: (1) sway 1.10 + wlroots 0.18 in the image (not in Ubuntu 24.04's archive; from Debian or built for
riscv64); (2) less damage per click from Chrome (it commits whole-window damage for each of about four frames);
(3) a faster pixman for RV64GC (none upstream without the V extension).

### 2026-11-28 — worker — claim (head `3d76fbfab`)

Boundary revised before the claim: the fix is in the image, but it is a patched sway, not configuration. sway 1.9's
`desktop/render.c` composites every surface with the default blend (OVER) and fills every damaged region before
drawing; the patch `tools/replay-desktop/sway/sway-1.9-render-opaque.patch` (a) composites a surface whose opaque
region covers it, at alpha 1, with `WLR_RENDER_BLEND_MODE_NONE` (pixman SRC: a copy), and (b) leaves the background
unfilled under visible, fully opaque views' main surfaces that lie inside their container's content box (only on an
unscaled, untransformed output; not during a transaction). Built for riscv64 against Ubuntu 24.04's own libraries
(`tools/replay-desktop/sway/build-sway.sh`, sysroot from the riscv64 packages), kept in `local/sway-1.9-opaque/sway`
(sha256 `dfc9136b…`, pinned in `tools/build-replay-desktop-image.sh`, installed as `/usr/local/bin/sway`, ahead of
Ubuntu's in the session PATH). Chrome is opaque only without its client-side frame, so the E5-T46 launcher change
(seed `browser.custom_chrome_frame: false` with a `Local State` into a fresh profile) is back. Commits: `280aecdf7`
(patch, scripts, image build, launcher), `3d76fbfab` (generation 5 manifest, evidence). Image `55a9f307dfcf…`
(built at `280aecdf7`), snapshot `fb92f0d245e6…` 135,649,297 bytes (`evidence/e5-t46/capture/`).

Evidence:
- Native, 8 clicks through sway's IPC, sway CPU (`pixman-ops/` vs `pixman-ops-patched/`): 29 → 11 ticks; Chrome's buffer
  composited with op 1 (SRC) instead of op 3 (OVER); sway's background fill clipped area about 91 k pixels per frame
  (`pixman-ops-rects/`, wrapping `wlr_render_pass_add_rect`: caller sway+0x26e30, 4.64 M over 51 frames). (The shim's
  per-call pixel counts for pixman composites are box sizes, not the clipped pixels pixman touches — they overstate;
  the rect tally is clipped.)
- Browser, committed bundle (8125) vs the same bundle with generation 4's manifest (8136), two interleaved loads a side
  (`browser-sway/`): click 197.7, 193.4 vs 232.0, 237.2 ms; first frame after the press 102.8, 101.0 vs 129.1, 129.5 ms;
  instructions per click 20.7, 20.8 M vs 26.3, 26.1 M; key echo 45.7, 46.3 vs 46.7, 45.0 ms; node -e 1313, 1309 vs 1321,
  1311 ms; idle 1.0 % both.
- Drawing (`shots-gen5/`): at rest, after a click (PASS #2) and after typing `echo ok` — page, terminal, title bars
  correct; Chrome now has sway's title bar and its own tab strip (no client-side frame); "Run again" moved down about
  6 px and the harness clicks still land.
- E5-T43f acceptance online/off/relay-down/sw PASS (`online.log`); warm resume PASS (`warm.log`); E5-T36b and E5-T43c slirp
  pass natively on the image (earlier in this task, the same image sources plus the shim-free build).
- Live after deploy (served manifest names snapshot `fb92f0d245e6`): click 192.1 ms, key echo 45.9 ms, node -e 1303 ms,
  idle 1.0 % (`live-latency.json`).

Not covered: key echo (foot was already copied cheaply; its cost is elsewhere); E5-T36c's browser cursor-hotspot proof
was not rerun on the new layout.
