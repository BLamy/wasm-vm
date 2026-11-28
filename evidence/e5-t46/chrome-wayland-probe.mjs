// E5-T46: what does Chrome tell sway about its surface? The session restarted with WAYLAND_DEBUG=1 (Chrome and
// foot inherit it from sway); Chrome's protocol log (its stderr, browser.log) shows set_opaque_region, the
// buffer formats it creates and the damage rectangles it commits.
import { bootNative } from "../../tools/replay-desktop/native-shell.mjs";
import { writeFile } from "node:fs/promises";
const [image, out] = process.argv.slice(2);
const g = await bootNative({ image, out, net: "--net", timeoutMin: 120, maxInstrs: "4000000000000" });
await g.waitFor((s) => /REPLAY_DESKTOP_READY/.test(s), "READY");
await g.rootShell();
const r = {};
await g.sh("kill $(pidof sway); sleep 3; kill $(pidof chrome) 2>/dev/null; sleep 1; rm -rf /run/user/1000/replay-chromium; (env WAYLAND_DEBUG=client su -s /bin/sh desktop -c /usr/local/bin/replay-desktop-session </dev/null >/dev/null 2>&1 &); sleep 1");
await g.waitFor((s) => (s.match(/REPLAY_CHROMIUM_READY/g) ?? []).length >= 2, "Chrome again");
await g.sh("sleep 10");
const L = "/home/desktop/.local/state/replay-chromium/browser.log";
r.lines = (await g.sh(`wc -l < ${L}`)).trim();
r.opaque = await g.sh(`grep -o 'set_opaque_region[^)]*)\\|wl_region@[0-9]*\\.add([^)]*)' ${L} | head -20`);
r.formats = await g.sh(`grep -o 'create_buffer([^)]*)' ${L} | head -8`);
r.damage = await g.sh(`grep -o 'damage_buffer([^)]*)\\|damage([^)]*)' ${L} | sort | uniq -c | sort -rn | head -20`);
r.commits = (await g.sh(`grep -c 'wl_surface@[0-9]*\\.commit()' ${L}`)).trim();
r.toplevel = await g.sh(`grep -o 'xdg_toplevel@[0-9]*\\.configure([^)]*)\\|set_window_geometry([^)]*)\\|zxdg_toplevel_decoration[^ ]* [^)]*)' ${L} | head -10`);
r.decoration = await g.sh(`grep -i 'decoration' ${L} | head -12`);
r.prefs = await g.sh("head -c 400 /home/desktop/.config/replay-chromium/Default/Preferences; echo; grep -o 'custom_chrome_frame[^,}]*' /home/desktop/.config/replay-chromium/Default/Preferences");
r.swayConf = await g.sh("grep -in 'decoration\\|border\\|titlebar\\|csd' /etc/replay-desktop/sway.conf");
g.stop();
await writeFile(`${out}/result.json`, JSON.stringify(r, null, 2));
console.log(JSON.stringify(r, null, 1));
