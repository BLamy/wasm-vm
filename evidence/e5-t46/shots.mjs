// E5-T46: screenshots of the desktop at rest, after a click on "Run again" and after typing, to check the
// patched sway draws everything (argv: base url, out dir).
import fs from "node:fs";
const [base, out] = process.argv.slice(2);
fs.mkdirSync(out, { recursive: true });
const { chromium } = await import(new URL("../../web/node_modules/playwright/index.mjs", import.meta.url));
const b = await chromium.launch({ executablePath: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" });
const p = await b.newPage({ viewport: { width: 1280, height: 800 }, serviceWorkers: "block" });
await p.addInitScript(() => window.addEventListener("wvm:desktop-ready", () => { window.__ready = 1; }));
await p.goto(`${base}/app.html?guest=replay-desktop&desktop=1&net=0#ide`);
await p.waitForFunction(() => window.__ready && document.getElementById("omarchy-boot-overlay")?.hidden === true, null, { timeout: 600000 });
await p.waitForTimeout(3000);
await p.screenshot({ path: `${out}/rest.png` });
const box = await p.locator("#ide-display-canvas").boundingBox();
await p.mouse.click(box.x + box.width * 93 / 1280, box.y + box.height * 516 / 800);
await p.waitForTimeout(4000);
await p.screenshot({ path: `${out}/after-click.png` });
await p.mouse.click(box.x + box.width * 1050 / 1280, box.y + box.height * 400 / 800);
await p.waitForTimeout(1500);
for (const k of ["KeyE", "KeyC", "KeyH", "KeyO", "Space", "KeyO", "KeyK"]) { await p.keyboard.press(k); await p.waitForTimeout(150); }
await p.keyboard.press("Enter");
await p.waitForTimeout(4000);
await p.screenshot({ path: `${out}/after-typing.png` });
await b.close();
