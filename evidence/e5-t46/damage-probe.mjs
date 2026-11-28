// E5-T46: what does sway repaint, and which surfaces does it treat as transparent? Native boot of the
// Replay desktop (browser topology), the session restarted with wlroots' scene debugging on:
// WLR_SCENE_HIGHLIGHT_TRANSPARENT_REGION tints every non-opaque surface area, WLR_SCENE_DEBUG_DAMAGE=highlight
// tints what each frame repainted. Screenshots with grim, returned over the serial shell as base64.
import { bootNative } from "../../tools/replay-desktop/native-shell.mjs";
import { writeFile, mkdir } from "node:fs/promises";
const [image, out] = process.argv.slice(2);
await mkdir(out, { recursive: true });
const g = await bootNative({ image, out, net: "--net", timeoutMin: 120, maxInstrs: "4000000000000" });
await g.waitFor((s) => /REPLAY_DESKTOP_READY/.test(s), "READY");
await g.rootShell();
const DESK = "su -s /bin/sh desktop -c";
const sock = async () => (await g.sh("ls /run/user/1000/sway-ipc.*.sock 2>/dev/null | head -1")).trim();
const shot = async (name) => {
  const s = await sock();
  await g.sh(`${DESK} 'SWAYSOCK=${s} WAYLAND_DISPLAY=wayland-1 XDG_RUNTIME_DIR=/run/user/1000 grim /tmp/${name}.png' 2>&1; ls -la /tmp/${name}.png`);
  const b64 = (await g.sh(`base64 -w0 /tmp/${name}.png; echo`)).replace(/\s+/g, "");
  await writeFile(`${out}/${name}.png`, Buffer.from(b64, "base64"));
};
const r = {};
r.waylandSocket = await g.sh("ls /run/user/1000/");
r.restart = await g.sh(`kill $(pidof sway); sleep 3; kill $(pidof chrome) 2>/dev/null; sleep 1; rm -rf /run/user/1000/replay-chromium; ls /run/user/1000/; (env WLR_SCENE_HIGHLIGHT_TRANSPARENT_REGION=1 WLR_SCENE_DEBUG_DAMAGE=highlight su -s /bin/sh desktop -c /usr/local/bin/replay-desktop-session </dev/null >/dev/null 2>&1 &); sleep 1; echo started`);
await g.waitFor((s) => (s.match(/REPLAY_CHROMIUM_READY/g) ?? []).length >= 2, "Chrome again");
await g.sh("sleep 8");
r.socketAfter = await g.sh("ls /run/user/1000/");
await shot("rest");
const pts = (await g.sh("for p in /proc/[0-9]*; do [ \"$(cat $p/comm 2>/dev/null)\" = sh ] && [ \"$(stat -c %U $p)\" = desktop ] && readlink $p/fd/0; done | grep pts | head -1")).trim();
r.pts = pts;
await g.sh(`printf 'damage probe line\\n' > ${pts}; sleep 0.3`);
await shot("after-foot-text");
r.foot = await g.sh("cat /etc/xdg/foot/foot.ini");
g.stop();
await writeFile(`${out}/result.json`, JSON.stringify(r, null, 2));
console.log(JSON.stringify(r, null, 1).slice(0, 1500));
