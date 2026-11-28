// E5-T46: can Chrome 108 on Wayland be made to drop its client-side frame and shadow margins? Native boot of
// generation 4; Chrome is stopped and restarted on its own in the running session with WAYLAND_DEBUG=client,
// once per variant; the buffer size it creates tells (821x815 = with margins; 789x773 = the window).
import { bootNative } from "../../tools/replay-desktop/native-shell.mjs";
import { writeFile } from "node:fs/promises";
const [image, out] = process.argv.slice(2);
const g = await bootNative({ image, out, net: "--net", timeoutMin: 120, maxInstrs: "4000000000000" });
await g.waitFor((s) => /REPLAY_DESKTOP_READY/.test(s), "READY");
await g.rootShell();
const P = "/home/desktop/.config/replay-chromium/Default/Preferences";
const BASE0 = "--ozone-platform=wayland --disable-gpu --no-first-run --no-default-browser-check --disable-background-networking --disable-component-update --disable-sync --password-store=basic --lang=en-US --num-raster-threads=1 --renderer-process-limit=1";
const BASE = `${BASE0} --user-data-dir=/home/desktop/.config/replay-chromium`;
const run = async (label, extra, prep = ":") => {
  await g.sh(`kill $(pidof chrome) 2>/dev/null; sleep 4; ${prep}`);
  const sock = (await g.sh("ls /run/user/1000/ | grep '^wayland-[0-9]*$' | head -1")).trim();
  await g.sh(`su -s /bin/sh desktop -c 'cd /home/desktop; XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=${sock} WAYLAND_DEBUG=client RECORD_REPLAY_DONT_RECORD=1 /opt/replay-chromium/chrome ${extra.includes("--user-data-dir") ? BASE0 : BASE} ${extra} file:///opt/replay-chromium/smoke.html > /tmp/${label}.log 2>&1 &'; sleep 40`);
  return {
    buffers: (await g.sh(`grep -o 'create_buffer([^)]*)' /tmp/${label}.log | sort | uniq -c | head -6`)).trim(),
    decoration: (await g.sh(`grep -o 'set_mode([0-9])\\|decoration_v1@[0-9]*\\.configure([0-9])' /tmp/${label}.log | head -4`)).trim(),
    geometry: (await g.sh(`grep -o 'set_window_geometry([^)]*)' /tmp/${label}.log | tail -1`)).trim(),
    pref: (await g.sh(`grep -o 'custom_chrome_frame[^,}]*' ${P} 2>/dev/null`)).trim(),
  };
};
const r = {};
const seedPrefs = (dir, localState) => `rm -rf ${dir}; mkdir -p ${dir}/Default; printf '%s\\n' '{"browser":{"custom_chrome_frame":false}}' > ${dir}/Default/Preferences; ${localState ? `printf '{}\\n' > ${dir}/'Local State';` : ":"} chown -R desktop ${dir}`;
r.freshPrefsOnly = await run("freshA", "--user-data-dir=/tmp/udA", seedPrefs("/tmp/udA", false));
r.freshPrefsOnly.prefAfter = (await g.sh("grep -o 'custom_chrome_frame[^,}]*' /tmp/udA/Default/Preferences")).trim();
r.freshPrefsAndLocalState = await run("freshB", "--user-data-dir=/tmp/udB", seedPrefs("/tmp/udB", true));
r.freshPrefsAndLocalState.prefAfter = (await g.sh("grep -o 'custom_chrome_frame[^,}]*' /tmp/udB/Default/Preferences")).trim();
g.stop();
await writeFile(`${out}/result.json`, JSON.stringify(r, null, 2));
console.log(JSON.stringify(r, null, 1));
