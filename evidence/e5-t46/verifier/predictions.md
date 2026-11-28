# E5-T46 verifier predictions (written before running anything or opening worker result files)

Read so far: AGENTS.md, the task file, the patch text. Nothing else.

- P1 patch provenance: `sway-1.9-render-opaque.patch` applies cleanly (no fuzz/offset beyond trivial) to `/opt/sway-1.9/sway/desktop/render.c`
  in `wasm-vm-sway-build`, and `build-sway.sh` is what produced it. A rebuild from the scripts gives a riscv64 ELF whose
  sha256 equals the pinned `dfc9136b…` OR differs only in non-semantic bytes (build-id / paths); `.text` identical.
- P2 culling logic vs sway 1.9 render.c: every pixel removed from the background fill is subsequently written by the
  culled view's main surface in the same frame with the same damage clip (render_view draws the main surface unclipped
  when its box lies inside the content box; render_texture intersects the same output damage). Specifically:
  - P2a `view_is_visible` agrees with what render_workspace actually draws (hidden tabbed/stacked children, other
    workspaces, scratchpad return false). Risk spot: if view_is_visible reads *pending* state while rendering uses
    *current* state, a tab switch could cull a view that is not drawn this frame -> unfilled area.
  - P2b fullscreen path untouched (patch only in the non-fullscreen branch).
  - P2c views drawn from saved buffers (transaction in flight) are never culled and saved buffers always blend (opaque=false).
  - P2d popups/subsurfaces are not culled (only `surface == view->surface`) and are drawn after the main surface.
  - P2e floating views over tiled views: draw order unchanged, so correctness holds.
  - P2f output scale != 1 or transform != normal: no culling.
- P3 SRC copy only when alpha==1 and opaque region covers the whole surface; title/marks textures and saved buffers keep OVER.
- P4 performance (interleaved, same bundle, gen5 8125 vs gen4 8136, n=8): click median gen5 at least 15 % below gen4
  (prediction: ~195 vs ~235 ms); key echo gen5 not slower than gen4 by more than 3 ms; node -e within 2 %; idle ~1 % both.
- P5 screenshots of gen5 (`shots.mjs`): page, terminal, title bars drawn, no garbage/stale pixels at rest, after click, after typing.
- P6 privacy: `tools/privacy/check-no-replay-backend.py` passes on `local/sway-1.9-opaque/sway`.
- P7 manifest: `web/artifacts-replay-desktop.json` names image 55a9f307dfcf / snapshot fb92f0d245e6 with chunk list
  `releases/rootfs/replay-desktop-55a9f307dfcf.chunks.json`, and the image build pins the sha of the local sway binary.
