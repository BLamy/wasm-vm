// E5-T46 round-2 verifier, novel attack: the cull guard only covers queued/pending transactions. After a
// transaction TIMES OUT on a frozen client, current == pending again (guard open) but the client's buffer is stale:
// its size no longer matches its content box. The cull must then rely on the box-inside-content check alone.
// Also: a translucent (opacity 0.5) floating foot over Chrome while Chrome repaints underneath.
// Patched (/usr/local/bin/sway) vs stock (/usr/bin/sway) in one native boot, both with -D txn-timeout=30000.
//   node evidence/e5-t46/verifier-r2/frozen-chrome-attack.mjs target/e5-t46/image-sway2/replay-desktop.ext4 evidence/e5-t46/verifier-r2/frozen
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
const desk = (cmd) => g.sh(`su -s /bin/sh desktop -c 'export ${ENV} SWAYSOCK=${SOCK}; ${cmd}' 2>&1`);
const shot = async (v, name) => {
  await desk(`grim /tmp/${name}.png`);
  const b64 = (await g.sh(`base64 -w0 /tmp/${name}.png; echo`)).replace(/\s+/g, "");
  await writeFile(`${out}/${v}-${name}.png`, Buffer.from(b64, "base64"));
};
const tree = async () => { await desk("swaymsg -t get_tree > /tmp/tree.json"); return g.sh(`grep -E '"(app_id|layout|visible|width|height)"' /tmp/tree.json | tr -s ' ' | head -80`); };
let ready = 1;
for (const [v, bin] of [["patched", "/usr/local/bin/sway"], ["stock", "/usr/bin/sway"]]) {
  const x = (r.variants[v] = { bin, trees: {} });
  await g.sh("kill -CONT $(pidof chrome) 2>/dev/null; kill $(pidof sway) 2>/dev/null; sleep 3; kill $(pidof chrome) 2>/dev/null; kill $(pidof foot) 2>/dev/null; sleep 2; rm -rf /run/user/1000/replay-chromium /run/user/1000/sway-ipc.*");
  await g.sh(`(su -s /bin/sh desktop -c 'export ${ENV} USER=desktop LOGNAME=desktop SHELL=/bin/sh XDG_SESSION_TYPE=wayland LANG=C.UTF-8 WLR_RENDERER=pixman WLR_DRM_NO_ATOMIC=1 LIBSEAT_BACKEND=seatd RECORD_REPLAY_DONT_RECORD=1; unset WAYLAND_DISPLAY; cd /home/desktop; exec ${bin} -D txn-timeout=30000 -c /etc/replay-desktop/sway.conf >/run/user/1000/sway.log 2>&1' </dev/null >/dev/null 2>&1 &); sleep 1; echo started`);
  ready += 1;
  await g.waitFor((s) => (s.match(/REPLAY_CHROMIUM_READY/g) ?? []).length >= ready, `Chrome ready (${v})`);
  await g.sh("sleep 15");
  x.exe = await g.sh("readlink /proc/$(pidof sway)/exe; sha256sum $(readlink /proc/$(pidof sway)/exe)");
  await shot(v, "0-rest");
  await desk("swaymsg \"[app_id=replay-terminal]\" opacity 0.5; sleep 4");
  // A: translucent floating foot over Chrome while Chrome repaints (click Run again).
  await desk("swaymsg exec \"foot --app-id=v3 sleep 100000\"; sleep 15; swaymsg \"[app_id=v3]\" floating enable; swaymsg \"[app_id=v3]\" resize set 400 300; swaymsg \"[app_id=v3]\" move position 150 300; swaymsg \"[app_id=v3]\" opacity 0.5; sleep 6");
  await shot(v, "1-float-translucent-before");
  await desk("swaymsg seat seat0 cursor set 105 522; swaymsg seat seat0 cursor press button1; swaymsg seat seat0 cursor release button1; sleep 8");
  await shot(v, "2-float-translucent-after-click");
  await desk("swaymsg \"[app_id=v3]\" kill; sleep 6; swaymsg seat seat0 cursor set 1270 790; sleep 2");
  x.trees.split = await tree();
  await shot(v, "3-split-before-freeze");
  // B: freeze Chrome, then shrink its tile: the transaction waits on Chrome, times out, Chrome keeps its old (larger) buffer.
  x.chrome = await g.sh("pidof chrome");
  await g.sh("kill -STOP $(pidof chrome); sleep 2");
  await desk("swaymsg \"[app_id=(?i)chrom]\" resize shrink width 200px; sleep 4");
  await shot(v, "4-frozen-shrink-during");
  await g.sh("sleep 34");
  await shot(v, "5-frozen-shrink-after-timeout");
  // C: grow it past the original: stale buffer now smaller than the content box (centered, culled only where it is).
  await desk("swaymsg \"[app_id=(?i)chrom]\" resize grow width 400px; sleep 4");
  await shot(v, "6-frozen-grow-during");
  await g.sh("sleep 34");
  x.trees.grown = await tree();
  await shot(v, "7-frozen-grow-after-timeout");
  // D: tabbed with the terminal (opacity 0.5) active, then switch to the frozen Chrome tab.
  await desk("swaymsg \"[app_id=replay-terminal]\" focus; swaymsg layout tabbed; sleep 4");
  await shot(v, "8-frozen-tabbed-terminal-during");
  await g.sh("sleep 34");
  await shot(v, "9-frozen-tabbed-terminal-after");
  await desk("swaymsg \"[app_id=(?i)chrom]\" focus; sleep 4");
  await shot(v, "10-frozen-tabbed-chrome-during");
  await g.sh("sleep 34");
  await shot(v, "11-frozen-tabbed-chrome-after");
  await g.sh("kill -CONT $(pidof chrome); sleep 15");
  await shot(v, "12-thawed");
  x.trees.end = await tree();
  x.log = await g.sh("tail -8 /run/user/1000/sway.log");
}
g.stop();
r.hostSeconds = g.hostSeconds();
await writeFile(`${out}/result.json`, JSON.stringify(r, null, 2));
console.log(JSON.stringify(r, null, 1).slice(0, 3000));
