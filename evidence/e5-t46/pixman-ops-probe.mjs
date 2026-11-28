// E5-T46: what does sway composite per click? A scratch image carries an LD_PRELOAD shim (not shipped) that
// tallies sway's pixman calls by operation and image sizes; the session is restarted with it, and 8 clicks
// on Chrome's "Run again" are made through sway's IPC (seat cursor set/press/release). Native boot.
import { bootNative } from "../../tools/replay-desktop/native-shell.mjs";
import { writeFile } from "node:fs/promises";
const [image, out] = process.argv.slice(2);
const g = await bootNative({ image, out, net: "--net", timeoutMin: 120, maxInstrs: "4000000000000" });
await g.waitFor((s) => /REPLAY_DESKTOP_READY/.test(s), "READY");
await g.rootShell();
const r = {};
await g.sh("kill $(pidof sway); sleep 3; kill $(pidof chrome) 2>/dev/null; sleep 1; rm -rf /run/user/1000/replay-chromium; (env LD_PRELOAD=/usr/local/lib/pixshim.so su -s /bin/sh desktop -c /usr/local/bin/replay-desktop-session </dev/null >/dev/null 2>&1 &); sleep 1");
await g.waitFor((s) => (s.match(/REPLAY_CHROMIUM_READY/g) ?? []).length >= 2, "Chrome again");
await g.sh("sleep 15");
const SW = "SWAYSOCK=$(ls /run/user/1000/sway-ipc.*.sock) swaymsg";
const dump = async () => { await g.sh("kill -USR1 $(pidof sway); sleep 1"); return await g.sh("cat /tmp/pixstats"); };
r.preloaded = await g.sh("grep -c pixshim /proc/$(pidof sway)/maps");
r.before = await dump();
r.ticksBefore = await g.sh("awk '{print $14+$15}' /proc/$(pidof sway)/stat");
for (let i = 0; i < 8; i++) {
  await g.sh(`su -s /bin/sh desktop -c '${SW} seat seat0 cursor set 93 516 >/dev/null; ${SW} seat seat0 cursor press button1 >/dev/null; ${SW} seat seat0 cursor release button1 >/dev/null'; sleep 3`);
}
r.title = await g.sh(`su -s /bin/sh desktop -c '${SW} -t get_tree' | grep -o 'Replay RISC-V PASS #[0-9]*' | head -1`);
r.after = await dump();
r.ticksAfter = await g.sh("awk '{print $14+$15}' /proc/$(pidof sway)/stat");
g.stop();
await writeFile(`${out}/result.json`, JSON.stringify(r, null, 2));
console.log(JSON.stringify(r, null, 1));
