// E5-T46 verifier: drawing attacks on the patched sway, with Ubuntu's stock sway (/usr/bin/sway, still in
// the image) as the control, in one native boot of the generation 5 image. Each variant restarts the session
// with `-D txn-timeout=30000` (only stretches how long an in-flight transaction may wait; default 200 ms).
//
// Scenes, each a grim screenshot: tabbed (terminal tab, then Chrome tab), stacked, foot fullscreen, foot
// floating over Chrome, Chrome context menu, opacity 0.5 on the terminal.
// Hazard: the patch decides "visible" with view_is_visible() (pending state + seat focus) while sway draws
// current state, and only skips views that have saved buffers. With a transaction in flight (a floating foot
// "v2", SIGSTOPped, being resized), a tab switch to Chrome is queued: pending says Chrome is the visible tab
// (no saved buffer yet), current still draws the terminal tab at opacity 0.5. Text written to the terminal
// damages its area (attempts 1-3: sway ignores the terminal's damage, it is hidden in pending state; attempt 4
// clicks Chrome's "Run again" instead, so the pending-visible Chrome commits and damages that area); the patched sway leaves the background unfilled there, so the half-transparent terminal is
// blended over the previous frame instead of over the grey background.
//   node evidence/e5-t46/verifier/visual-attack.mjs target/e5-t46/image-sway/replay-desktop.ext4 evidence/e5-t46/verifier/visual
import { bootNative } from "../../../tools/replay-desktop/native-shell.mjs";
import { writeFile, mkdir } from "node:fs/promises";
const [image, out] = process.argv.slice(2);
await mkdir(out, { recursive: true });
const g = await bootNative({ image, out, net: "--net", timeoutMin: 240, maxInstrs: "8000000000000" });
await g.waitFor((s) => /REPLAY_DESKTOP_READY/.test(s), "READY");
await g.rootShell();
const r = { startedAt: g.startedAt, variants: {} };
const ENV = "HOME=/home/desktop USER=desktop XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-1 PATH=/usr/local/bin:/usr/bin:/usr/sbin";
const SOCK = "$(ls /run/user/1000/sway-ipc.*.sock | head -1)";
// Run as desktop with the session environment; cmd must not contain single quotes.
const desk = (cmd) => g.sh(`su -s /bin/sh desktop -c 'export ${ENV} SWAYSOCK=${SOCK}; ${cmd}' 2>&1`);
const shot = async (v, name) => {
  await desk(`grim /tmp/${name}.png`);
  const b64 = (await g.sh(`base64 -w0 /tmp/${name}.png; echo`)).replace(/\s+/g, "");
  await writeFile(`${out}/${v}-${name}.png`, Buffer.from(b64, "base64"));
};
let ready = 1;
for (const [v, bin] of [["patched", "/usr/local/bin/sway"], ["stock", "/usr/bin/sway"]]) {
  const x = (r.variants[v] = { bin });
  await g.sh("kill $(pidof sway) 2>/dev/null; sleep 3; kill $(pidof chrome) 2>/dev/null; kill $(pidof foot) 2>/dev/null; sleep 2; rm -rf /run/user/1000/replay-chromium /run/user/1000/sway-ipc.*");
  await g.sh(`(su -s /bin/sh desktop -c 'export ${ENV} USER=desktop LOGNAME=desktop SHELL=/bin/sh XDG_SESSION_TYPE=wayland LANG=C.UTF-8 WLR_RENDERER=pixman WLR_DRM_NO_ATOMIC=1 LIBSEAT_BACKEND=seatd RECORD_REPLAY_DONT_RECORD=1; unset WAYLAND_DISPLAY; cd /home/desktop; exec ${bin} -D txn-timeout=30000 -c /etc/replay-desktop/sway.conf >/run/user/1000/sway.log 2>&1' </dev/null >/dev/null 2>&1 &); sleep 1; echo started`);
  ready += 1;
  await g.waitFor((s) => (s.match(/REPLAY_CHROMIUM_READY/g) ?? []).length >= ready, `Chrome ready (${v})`);
  await g.sh("sleep 15");
  x.exe = await g.sh("readlink /proc/$(pidof sway)/exe; sha256sum $(readlink /proc/$(pidof sway)/exe)");
  await shot(v, "0-rest");
  if ((process.env.SCENES ?? "patched,stock").split(",").includes(v)) {
  await desk("swaymsg \"[app_id=replay-terminal]\" focus; swaymsg layout tabbed; sleep 4");
  await shot(v, "1-tabbed-terminal");
  await desk("swaymsg \"[app_id=(?i)chrom]\" focus; sleep 6");
  await shot(v, "2-tabbed-chrome");
  await desk("swaymsg layout stacking; sleep 6");
  await shot(v, "3-stacked-chrome");
  await desk("swaymsg layout splith; sleep 4; swaymsg \"[app_id=replay-terminal]\" focus; swaymsg fullscreen enable; sleep 6");
  await shot(v, "4-terminal-fullscreen");
  await desk("swaymsg fullscreen disable; sleep 4; swaymsg floating enable; swaymsg resize set 500 300; swaymsg move position 200 200; sleep 6");
  await shot(v, "5-terminal-floating");
  await desk("swaymsg floating disable; sleep 6; swaymsg seat seat0 cursor set 300 400; swaymsg seat seat0 cursor press button3; swaymsg seat seat0 cursor release button3; sleep 8");
  await shot(v, "6-chrome-context-menu");
  await desk("swaymsg seat seat0 cursor set 1200 780; swaymsg seat seat0 cursor press button1; swaymsg seat seat0 cursor release button1; sleep 4; swaymsg \"[app_id=replay-terminal]\" opacity 0.5; sleep 4");
  await shot(v, "7-terminal-opacity");
  } else {
    await desk("swaymsg \"[app_id=replay-terminal]\" opacity 0.5; sleep 4");
  }
  // Hazard set-up: a floating foot (v2) on top, then tabbed {Chrome, terminal}, terminal active.
  await desk("swaymsg exec \"foot --app-id=v2 sleep 100000\"; sleep 15; swaymsg \"[app_id=v2]\" floating enable; swaymsg \"[app_id=v2]\" resize set 300 200; swaymsg \"[app_id=v2]\" move position 950 30; sleep 6");
  await desk("swaymsg \"[app_id=replay-terminal]\" focus; swaymsg layout tabbed; sleep 6");
  await desk("swaymsg -t get_tree > /tmp/tree.json");
  x.tree = await g.sh(`grep -E '"(app_id|layout|visible|focused)"' /tmp/tree.json | tr -s ' ' | head -60`);
  await shot(v, "8-hazard-before");
  // The foot process itself (comm foot), first line only; open errors for vanished pids are silenced.
  const v2 = (await g.sh("for p in /proc/[0-9]*; do { [ \"$(cat $p/comm)\" = foot ] && tr \"\\0\" \" \" < $p/cmdline | grep -q \"app-id=v2\" && echo ${p#/proc/}; } 2>/dev/null; done | head -1")).trim().split("\n")[0];
  if (!/^\d+$/.test(v2)) throw new Error(`no v2 pid: ${v2}`);
  // The terminal's own shell: the sh whose parent is the foot started with --app-id=replay-terminal (a shell
  // left over from an earlier session can hold a dead pts).
  const pts = (await g.sh("for p in /proc/[0-9]*; do { [ \"$(cat $p/comm)\" = foot ] && tr \"\\0\" \" \" < $p/cmdline | grep -q \"app-id=replay-terminal\" && f=${p#/proc/}; } 2>/dev/null; done; for p in /proc/[0-9]*; do { [ \"$(cat $p/comm)\" = sh ] && grep -q \"^PPid:[[:space:]]*$f\$\" $p/status && readlink $p/fd/0; } 2>/dev/null; done | head -1")).trim().split("\n")[0];
  if (!/^\/dev\/pts\/\d+$/.test(pts)) throw new Error(`no terminal pts: ${pts}`);
  x.v2 = v2; x.pts = pts;
  await g.sh(`kill -STOP ${v2}`);
  // T1: resize the stopped v2 (waits up to 30 s); T2 (queued): switch the tab to Chrome; then damage the terminal.
  await desk(`swaymsg \"[app_id=v2]\" resize set 320 220; swaymsg \"[app_id=(?i)chrom]\" focus; i=0; while [ $i -lt 40 ]; do echo hazard line $i > ${pts}; i=$((i+1)); done; swaymsg seat seat0 cursor set 105 522; swaymsg seat seat0 cursor press button1; swaymsg seat seat0 cursor release button1; sleep 4; grim /tmp/9-hazard-during.png`);
  const b64 = (await g.sh("base64 -w0 /tmp/9-hazard-during.png; echo")).replace(/\s+/g, "");
  await writeFile(`${out}/${v}-9-hazard-during.png`, Buffer.from(b64, "base64"));
  await g.sh(`kill -CONT ${v2}; sleep 35`);
  await shot(v, "10-hazard-after");
  x.log = await g.sh("tail -5 /run/user/1000/sway.log");
}
g.stop();
r.hostSeconds = g.hostSeconds();
await writeFile(`${out}/result.json`, JSON.stringify(r, null, 2));
console.log(JSON.stringify(r, null, 1).slice(0, 3000));
