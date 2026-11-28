# E5-T46 round-2 verifier predictions (written before rerunning anything or opening round-2 result files beyond the claim text)

Read so far: AGENTS.md, the task file (round-1 verifier entry + round-2 claim), the round-2 diff of tools/ and the manifest,
the patch, and sway 1.9 source in `wasm-vm-sway-build:/opt/sway-1.9` (view.c view_is_visible, transaction.c, seat.c, render.c).

Source audit (done before predictions, so stated as reasoning, not prediction):
- Transactions: `_transaction_commit_dirty` either applies synchronously (num_waiting == 0) or leaves the transaction in
  `queued_transaction`; later changes accumulate in `pending_transaction`. So with both NULL, current == pending for every
  node that was committed. The only remaining gap is dirty-but-uncommitted nodes (`server.dirty_nodes`); every
  visibility-relevant mutation I found (seat_set_raw_focus, seat_set_workspace_focus) dirties the node and its parent, and
  the uncommitted-at-return paths I found (keyboard refocus, inhibitor refocus) re-focus the same node (no visibility change).
- Rendering is synchronous inside the frame handler: no event dispatch between the cull and the draw, so no transaction can
  start in between.
- sway 1.9 has no workspace animations; output position (`output->lx/ly`) is non-transactional but used identically by the
  cull (content box) and the draw (output_view_for_each_surface).
- Residual theoretical gap: multi-seat. `input_manager_current_seat()` is the handler-context seat at commit time but the
  default seat at render time; a command run from a second seat's keybinding could make `view_is_visible` (seat0 focus) and
  `current.focused_inactive_child` (seat1 focus at commit) disagree with no transaction. Not reachable with the image's single
  seat0 and no second keyboard; noted, not attacked.

Predictions:
- R1 guard: the only change in the patch vs round 1 is the `queued_transaction == NULL && pending_transaction == NULL`
  condition on the cull; nothing else in render.c differs.
- R2 binary: a fresh `apt-get source sway` + committed patch, built with build-sway.sh's meson/ninja/strip steps in the same
  container, gives sha256 7c9a3bac797d284fe95996ee42f44e826a7aff57521ae25359a3b76dd6375268 = `local/sway-1.9-opaque/sway`;
  `target/e5-t46/image-sway2/replay-desktop.ext4` carries the same bytes at /usr/local/bin/sway, and its sha256 is 0f83b665daea….
- R3 hazard rerun (round-1 harness, unchanged, on image-sway2): `9-hazard-during` patched vs stock 0 differing pixels; all
  other scenes 0 except Chrome-spinner-only diffs in `0-rest` / `3-stacked-chrome` (bbox inside x 22-116, y 34-116).
- R4 novel attack (frozen Chrome, resize transaction that times out): Chrome SIGSTOPped in a split layout, terminal at
  opacity 0.5; `layout tabbed`/`splitv`/`resize` changes Chrome's content box, the transaction waits on the frozen Chrome
  (txn-timeout 30 s) and then times out, leaving Chrome's stale buffer (old size) inside a different content box with no
  transaction in flight (the guard no longer applies; the box-inside-content check must carry it). Screenshots during the
  wait, after the timeout while Chrome is still frozen, and after SIGCONT: patched == stock (0 px, or spinner-only).
- R5 perf (one interleaved pair, 8125 gen 5 vs 8136 gen 4): click median gen 5 at least 10 % below gen 4 (~195 vs ~233 ms);
  instructions per click ~20.6 M vs ~26.1 M; key echo within 5 ms; idle ~1 % both.
- R6 deploy: the live manifest https://wasm-vm.pages.dev/artifacts-replay-desktop.json names snapshot 87508a394556…,
  chunk manifest 0e5bc06c…, image 0f83b665daea…, byte-identical to web/artifacts-replay-desktop.json.
- R7 privacy: check-no-replay-backend.py OK on the new binary.

## Results (appended after the runs)
- R1 HELD — round-1→round-2 patch diff is the guard (plus a comment) only.
- R2 HELD — fresh apt-get source + patch: render.c identical to /opt/sway-1.9's; rebuilt stripped binary 7c9a3bac… = pin = local/;
  image-sway2 sha256 0f83b665daea…; the booted /usr/local/bin/sway hashes 7c9a3bac… (hazard/result.json, frozen/result.json).
- R3 HELD — hazard-diff.txt: 9-hazard-during 0 px (round 1: 813,492); in-flight state reached (before→during 146 px, during→after
  997,798 px in both variants); only spinner diffs in 0-rest (338 px) and 3-stacked (625 px).
- R4 HELD — frozen-diff.txt: all 13 scenes 0 px except 0-rest spinner (339 px). Tree after the grow timeout: Chrome content 989x773,
  its geometry still 789x773 (stale, centred) — the guard-open, stale-buffer case was exercised.
- R5 HELD — perf-summary.txt: click 202.6 vs 232.4 ms (−12.8 %), pressed frame 104.9 vs 127.6, instructions 20.6 vs 26.0 M,
  echo 44.6 vs 46.9, node 1310 vs 1319, idle 1 % both.
- R6 HELD — live manifest identical to web/artifacts-replay-desktop.json except URLs rewritten to R2 sha256-addressed objects;
  names snapshot 87508a394556…; all four R2 objects 200 with the manifest sizes; chunk manifest fetched from R2 hashes 0e5bc06c….
- R7 HELD — privacy check OK.
