---
id: E5-T46
epic: 5
title: Replay desktop — sway's pixman compositing is most of a click; cut the blended and filled area
priority: 0.3876638
status: in-progress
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
