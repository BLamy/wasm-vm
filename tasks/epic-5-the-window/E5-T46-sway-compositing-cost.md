---
id: E5-T46
epic: 5
title: Replay desktop — sway's pixman compositing is most of a click; cut the blended and filled area
priority: 0.3876638
status: verified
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

### 2026-11-28 — verifier — VERDICT: refuted

Fresh session, head `27494ad67`. Predictions written first: `evidence/e5-t46/verifier/predictions.md`. Everything below is in
`evidence/e5-t46/verifier/`.

- P2a cull visibility vs. what is drawn — **FAILED**. The patch decides what to cull with `view_is_visible()`
  (`sway/tree/view.c:1339`: *pending* workspace, pending parent, seat focus) and walks the *pending* lists
  (`workspace_for_each_container`: `ws->tiling`/`ws->floating`), but `render_output` draws *current* state
  (`ws->current.focused_inactive_child`, render.c:974/991). The only transaction guard is "this view has no saved buffers".
  A change queued behind an in-flight transaction (`server.queued_transaction`, transaction.c:464) has no saved buffers yet,
  so the claim's "not during a transaction" does not hold. Repro (`visual-attack.mjs`, native boot of image `55a9f307dfcf`,
  same boot runs patched `/usr/local/bin/sway` dfc9136b… and Ubuntu's `/usr/bin/sway` 8d6288f2… as control, both with
  `-D txn-timeout=30000` so the in-flight window is long enough to act in; the default is 200 ms): tabbed {Chrome, terminal at
  `opacity 0.5`}, terminal tab current; a floating foot `v2` is SIGSTOPped and resized (T1 waits); then `focus` Chrome (queued)
  and a click on "Run again" (Chrome is visible in pending state, so it commits and is damaged). Patched frame
  `visual4/patched-9-hazard-during.png` vs the stock frame `visual4/stock-9-hazard-during.png`: **813,492 pixels differ**
  (`hazard-diff.txt`); at (300,500) patched (36,42,52) vs stock (45,49,56); a ghost of the "Run again" button at (100,520)
  (31,38,50). Stock before→during: 146 pixels (Chrome's tab title only). The half-transparent terminal is composited over the
  previous frame because the background under Chrome's area (culled; not drawn this frame) was never filled. Once T1 times out
  both agree (`*-10-hazard-after.png`: 0 pixels differ). Needs container opacity < 1 (or any current view that does not cover
  the culled area) plus a queued layout change — reachable from the terminal with `swaymsg`, and transient — but it is wrong
  drawing caused by this diff (patch hunk `cull_opaque_container`, `view_is_visible(view)` and `workspace_for_each_container`).
  Demand: cull only from current state (e.g. skip culling whenever `server.queued_transaction` or `server.pending_transaction`
  is non-NULL, or derive visibility from `current` the way render_workspace does), and re-record this scenario showing
  patched == stock. (Attempts 1–3, `visual/`, `visual2/`, `visual3/`, damaged only via the terminal's pty: sway ignores damage
  from pending-hidden views, nothing redrew — 0-pixel diffs, not evidence either way.)
- P1 provenance / reproducibility — **HELD**. The committed patch applies cleanly to a fresh `apt-get source sway`
  (1.9-1build2); result is byte-identical to the worker's `/opt/sway-1.9` render.c; rebuilt with build-sway.sh's meson/ninja/strip
  steps → sha256 `dfc9136b…` = pinned = `local/` (`rebuild-and-privacy.txt`; same container sysroot, apt/sysroot steps not
  re-run from a clean ubuntu:24.04). The image holds it at `/usr/local/bin/sway` and the boots run it.
- P2b–P2f, P3 drawing on ordinary layouts — **HELD**. Patched vs stock, same boot sequence (`scene-diff.txt`): tabbed
  (terminal, Chrome), fullscreen, floating terminal over Chrome, Chrome context menu (popup), opacity 0.5: 0 differing pixels;
  rest and stacked differ only in Chrome's tab loading spinner (x 22–116, y 34–89; x 74–101, y 88–116). Fullscreen branch
  untouched; saved buffers and title/marks textures keep OVER; culling gated on scale 1 / normal transform.
- P4 performance — **HELD** for the acceptance (gen 5 faster), my own ≥15 % bar missed narrowly. Interleaved, n=8, same
  bundle (`perf-summary.txt`): click median 201.6, 196.8 ms (gen 5, 8125) vs 231.1, 236.1 ms (gen 4, 8136) = −14.7 %;
  pressed frame 101/102 vs 124/131 ms; instructions per click 20.5/20.65 M vs 26.35/26.15 M; key echo 41.4/41.5 vs 42.4/48.0 ms;
  node −e 1318/1314 vs 1330/1303 ms; idle 1 % both; only the favicon 404.
- Concentration acceptance — **HELD** (the claim cited only the reverted round-3 gen 5; rerun here): click hottest page
  42.4 % of samples on gen 4 vs 16.8 % on gen 5, samples 350 k vs 232 k (`concentration-gen4.json`,
  `concentration-gen5-final.json`); page addresses differ by ASLR, so "hottest page = pixman" is inferred from E4-T40c1.
- P5 browser screenshots — **HELD**: `shots-gen5/` (rest, after click PASS #2, `echo ok` → `ok`) correct.
- P6 privacy — **HELD**: `check-no-replay-backend.py` OK on the binary and `tools/replay-desktop/sway`.
- P7 manifest — **HELD**: chunk list aa3b4e7f…, img.gz 5a754de6…, snapshot fb92f0d2…, imageSha256 55a9f307… match the files.
- Not checked: E5-T36b/E5-T43c/E5-T43f/warm-resume reruns (carry forward as the worker's, unchanged boundary except sway);
  buffer-scaled (viewporter) opaque surfaces under SRC with bilinear edges (scale-1 output, no such client seen); a fresh
  ubuntu:24.04 rerun of build-sway.sh's apt/sysroot steps.
- SUITE: n/a until the refutation clears; `visual-attack.mjs` + `pngdiff.py` are the re-record harness for the demand.

Commands: `docker exec wasm-vm-sway-build …` (rebuild); `node tools/perf/desktop-latency.mjs --url http://127.0.0.1:{8125,8136}
--app /app.html --query=&net=0 --scenarios click,type,node,idle --n 8 --idle-s 30` ×2 interleaved (`perf-run.sh`);
`node tools/perf/code-page-concentration.mjs` on 8125 and 8136; `node evidence/e5-t46/shots.mjs http://127.0.0.1:8125
evidence/e5-t46/verifier/shots-gen5`; `SCENES=… node evidence/e5-t46/verifier/visual-attack.mjs
target/e5-t46/image-sway/replay-desktop.ext4 evidence/e5-t46/verifier/visual{,2,3,4}`; `python3 pngdiff.py`.

### 2026-11-28 — worker — round 2 claim (head `31979c7ad`)

Response to the round-1 refutation (cull read the requested layout while sway draws the applied one): the background
cull now runs only when no sway transaction is queued or pending (`server.queued_transaction == NULL &&
server.pending_transaction == NULL`), the verifier's own demand. Commits: `84c89e607` (patch, binary pin
`7c9a3bac…`), `31979c7ad` (image `0f83b665daea…` built at `84c89e607`, `evidence/e5-t46/image-build-2.json`; snapshot
`87508a394556…` 135,100,903 bytes, `capture2/`; manifest; the unused `55a9f307dfcf` chunk manifest removed).

- The verifier's attack, rerun unchanged on the new image (`node evidence/e5-t46/verifier/visual-attack.mjs
  target/e5-t46/image-sway2/replay-desktop.ext4 evidence/e5-t46/round2-hazard`; `round2-hazard/diff.txt` with the
  verifier's `pngdiff.py`): patched vs stock sway, `9-hazard-during` 0 differing pixels (was 813,492); every other scene
  0, except `0-rest` (336 px) and `3-stacked-chrome` (625 px) at Chrome's tab spinner, as in round 1.
- Browser, committed bundle vs generation 4's manifest on the same bundle (`browser-sway2/`): click 196.2, 194.6 vs 233.5,
  235.4 ms; instructions per click 20.6, 20.8 M vs 26.0, 26.2 M; key echo 43.7, 44.8 vs 47.1, 38.6 ms; node -e 1323, 1303
  vs 1284, 1308 ms; idle 1.1, 1.0 vs 1.0, 1.0 %.
- E5-T43f online/off/relay-down/sw PASS (`online2.log`); warm resume PASS (`warm2.log`); deployed (`deploy2.log`).

### 2026-11-28 — verifier (round 2) — VERDICT: verified

Fresh session (neither the worker nor the round-1 verifier), head `8a5c12395`. Predictions first:
`evidence/e5-t46/verifier-r2/predictions.md` (results appended at the end); everything below is in `evidence/e5-t46/verifier-r2/`.
Round-1 HELD results (P2b–P2f/P3 ordinary-layout drawing, P5 shots, concentration) carried forward: the only code change
is the cull guard, which can only turn culling off.

- Round-1 refutation (P2a, cull reads requested state, draw uses applied state) — **HELD now**. Source audit of sway 1.9
  (`wasm-vm-sway-build:/opt/sway-1.9`): `_transaction_commit_dirty` either applies synchronously or leaves the transaction in
  `queued_transaction`, later changes accumulate in `pending_transaction`, so with both NULL every committed node has
  current == pending. Every visibility-relevant mutation found (`seat_set_raw_focus`, `seat_set_workspace_focus`) dirties the
  node and its parent; the uncommitted-at-return paths (keyboard/inhibitor refocus) re-focus the same node. Rendering is
  synchronous in the frame handler, so no transaction can start between cull and draw; sway 1.9 has no workspace
  animations; `output->lx/ly` is non-transactional but used identically by cull and draw. Rerun of the round-1 harness on
  `image-sway2` (`hazard/`, `hazard-diff.txt`): `9-hazard-during` patched vs stock **0 px** (round 1: 813,492); the in-flight
  state was really reached (before→during 146 px, during→after 997,798 px, identical in both variants); other scenes 0 px
  except Chrome's tab spinner in `0-rest` (338 px, x 22–116 y 34–89) and `3-stacked-chrome` (625 px, x 74–101 y 88–116).
- Novel attack: guard open but client buffer stale — **HELD**. `frozen-chrome-attack.mjs` (`frozen/`, `frozen-diff.txt`), one
  native boot, patched vs stock, `txn-timeout=30000`, terminal at opacity 0.5: (a) translucent (0.5) floating foot over Chrome
  while Chrome repaints under it (click → PASS #2); (b) Chrome SIGSTOPped, its tile shrunk, then grown, then tabbed with the
  terminal and switched to Chrome — screenshots during each wait and after each transaction TIMED OUT (no transaction in
  flight, Chrome's 789x773 buffer stale in a 989x773 content box per the tree in `frozen/result.json`), then after SIGCONT.
  All 13 scenes 0 differing pixels except the `0-rest` spinner (339 px). Consecutive patched frames differ (e.g. grow
  during→after 452,650 px), so the scenes did change.
- Binary pin — **HELD**. Fresh `apt-get source sway` + committed patch: `render.c` byte-identical to the worker's tree;
  rebuilt (build-sway.sh's meson/ninja/strip, same container sysroot) stripped sha256 `7c9a3bac…` = pin in
  `build-replay-desktop-image.sh`/`assemble.py` = `local/sway-1.9-opaque/sway`; `image-sway2/replay-desktop.ext4` hashes
  `0f83b665daea…` and its booted `/usr/local/bin/sway` hashes `7c9a3bac…` (both result.json). Privacy check OK.
- Performance — **HELD**. One interleaved pair, same bundle (`perf-summary.txt`): click median 202.6 ms (gen 5, 8125) vs
  232.4 ms (gen 4, 8136), pressed frame 104.9 vs 127.6 ms, instructions per click 20.6 vs 26.0 M, key echo 44.6 vs 46.9 ms,
  node −e 1310 vs 1319 ms, idle 1 % both; only the favicon 404. Consistent with round 1 and the worker's numbers.
- Deploy — **HELD**. Live `https://wasm-vm.pages.dev/artifacts-replay-desktop.json` (fetched 20:23 UTC, `max-age=0,
  must-revalidate`) names snapshot `87508a394556…`, chunk manifest `0e5bc06c…`, image `0f83b665daea…`; it differs from the
  repo manifest only in URLs (rewritten by the deploy to sha256-addressed R2 objects). All four objects answer 200 with the
  manifest sizes; the chunk manifest fetched from R2 hashes `0e5bc06c…`; local snap.gz/img.gz/chunks hash as listed and the
  decompressed image is `0f83b665daea…`. The worker's stale read was transient.
- COVERAGE: the changed hunk (guard) is exercised both ways — skipped during the hazard's in-flight transaction (0 px vs
  stock), active otherwise (instructions per click 20.6 vs 26.0 M).
- Residual, not attacked (no-fire: not reachable in the shipped single-seat image): with two seats, a command run from a
  second seat's binding computes `focused_inactive_child` with that seat while `view_is_visible` at render time uses the
  default seat, with no transaction in flight.
- Not checked: E5-T36b/E5-T43c reruns on the new image (unchanged boundary except the guard; carried forward), E5-T43f /
  warm-resume reruns (worker's `online2.log`, `warm2.log`, not repeated), a fresh-ubuntu:24.04 rerun of build-sway.sh's
  apt/sysroot steps, browser screenshots of gen 5 on the new snapshot (perf runs loaded it; click results PASS).
- SUITE: `evidence/e5-t46/verifier/visual-attack.mjs`, `evidence/e5-t46/verifier-r2/frozen-chrome-attack.mjs` and
  `pngdiff.py` are the re-runnable patched-vs-stock drawing harness for any later change to the sway patch; no `make verify-*`
  target added (writes limited to evidence).

Commands: `node evidence/e5-t46/verifier/visual-attack.mjs target/e5-t46/image-sway2/replay-desktop.ext4
evidence/e5-t46/verifier-r2/hazard`; `node evidence/e5-t46/verifier-r2/frozen-chrome-attack.mjs
target/e5-t46/image-sway2/replay-desktop.ext4 evidence/e5-t46/verifier-r2/frozen`; `python3 evidence/e5-t46/verifier/pngdiff.py`;
`docker exec wasm-vm-sway-build …` (fresh source, patch, meson/ninja/strip, sha256); `node tools/perf/desktop-latency.mjs --url
http://127.0.0.1:{8125,8136} --app /app.html --query=&net=0 --scenarios click,type,node,idle --n 8 --idle-s 30`;
`curl` of the live manifest and its R2 objects; `python3 tools/privacy/check-no-replay-backend.py local/sway-1.9-opaque/sway
tools/replay-desktop/sway`.
