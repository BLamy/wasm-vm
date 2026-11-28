// E5-T46: is sway already repainting the whole output on every frame? Native boot of generation 4: sway's
// CPU (utime+stime, USER_HZ ticks) over 100 one-character updates in foot, first as shipped, then with sway
// restarted under WLR_SCENE_DEBUG_DAMAGE=rerender (forced full repaint). Equal costs mean damage tracking is
// already lost. Also: the wlroots debug variable names in the library, and the environment sway received.
import { bootNative } from "../../tools/replay-desktop/native-shell.mjs";
import { writeFile } from "node:fs/promises";
const [image, out] = process.argv.slice(2);
const g = await bootNative({ image, out, net: "--net", timeoutMin: 120, maxInstrs: "4000000000000" });
await g.waitFor((s) => /REPLAY_DESKTOP_READY/.test(s), "READY");
await g.rootShell();
const r = {};
r.wlrNames = await g.sh("for f in /usr/lib/riscv64-linux-gnu/libwlroots*.so*; do grep -ao 'WLR_[A-Z_]*' $f; done | sort -u | tr '\\n' ' '");
const ticks = async () => {
  const t = await g.sh("for c in sway foot; do p=$(pidof $c | cut -d' ' -f1); awk -v c=$c '{print c, $14+$15}' /proc/$p/stat; done");
  return Object.fromEntries(t.trim().split("\n").map((l) => l.split(" ")).map(([k, v]) => [k, Number(v)]));
};
const pts = async () => (await g.sh("for p in /proc/[0-9]*; do [ \"$(cat $p/comm 2>/dev/null)\" = sh ] && [ \"$(stat -c %U $p)\" = desktop ] && readlink $p/fd/0; done | grep pts | head -1")).trim();
const updates = async (label) => {
  const tty = await pts();
  await g.sh("sleep 3");
  const a = await ticks();
  const t0 = Number((await g.sh("cut -d' ' -f1 /proc/uptime")).trim());
  await g.sh(`i=0; while [ $i -lt 100 ]; do printf 'x' > ${tty}; sleep 0.05; i=$((i+1)); done`);
  const t1 = Number((await g.sh("cut -d' ' -f1 /proc/uptime")).trim());
  const z = await ticks();
  r[label] = { tty, guestSeconds: +(t1 - t0).toFixed(2), swayTicks: z.sway - a.sway, footTicks: z.foot - a.foot };
};
await updates("shipped");
r.restart = await g.sh("kill $(pidof sway); sleep 3; kill $(pidof chrome) 2>/dev/null; sleep 1; rm -rf /run/user/1000/replay-chromium; (env WLR_SCENE_DEBUG_DAMAGE=rerender su -s /bin/sh desktop -c /usr/local/bin/replay-desktop-session </dev/null >/dev/null 2>&1 &); sleep 1; echo started");
await g.waitFor((s) => (s.match(/REPLAY_CHROMIUM_READY/g) ?? []).length >= 2, "Chrome again");
await g.sh("sleep 10");
r.swayEnv = await g.sh("tr '\\0' '\\n' < /proc/$(pidof sway)/environ | grep WLR_");
await updates("rerender");
g.stop();
await writeFile(`${out}/result.json`, JSON.stringify(r, null, 2));
console.log(JSON.stringify(r, null, 1));
