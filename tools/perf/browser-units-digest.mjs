// E4-T40c4: the browser page-unit host (crates/wasm/src/page_units.rs — WebAssembly.Module per page,
// installed in the Rust module's own function table) against the interpreter, on V8, from the
// SHIPPED bundle's wasm. Boots the busybox kernel + initramfs on the retire-count clock (no
// input) for N instructions with the turbo loop, twice without units (the interpreter must
// reproduce itself) and once per threshold, and compares the machine state digests and retired
// counts.
//
//   node tools/perf/browser-units-digest.mjs [PKG_DIR] [INSTRUCTIONS] [THRESHOLDS]
//   e.g. node tools/perf/browser-units-digest.mjs web/dist/pkg 600000000 2,256,131072
//
// The guest's only host inputs are pinned: the RTC (`Date.now`) reads a fixed time and virtio-rng
// (`crypto.getRandomValues`) gets a seeded byte stream restarted for every run.
//
// Exit 0 when every run matches the interpreter's digest (and units retired instructions), 1 when
// one does not, 2 when the interpreter does not reproduce itself.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const [pkgArg = "web/dist/pkg", nArg = "600000000", tArg = "2,256,131072"] = process.argv.slice(2);
const pkg = path.resolve(repo, pkgArg);
const N = Number(nArg);
const thresholds = tArg.split(",").map(Number);
Date.now = () => 1_700_000_000_000;
let seed = 0;
const random = (array) => {
  const bytes = new Uint8Array(array.buffer, array.byteOffset, array.byteLength);
  for (let i = 0; i < bytes.length; i++) {
    seed = (seed * 1103515245 + 12345) >>> 0;
    bytes[i] = seed >>> 24;
  }
  return array;
};
Object.defineProperty(globalThis.crypto, "getRandomValues", { value: random, configurable: true });
const mod = await import(pathToFileURL(path.join(pkg, "wasm_vm_wasm.js")).href);
mod.initSync({ module: fs.readFileSync(path.join(pkg, "wasm_vm_wasm_bg.wasm")) });
const kernel = fs.readFileSync(path.join(repo, "releases/kernel/6.6.63/Image"));
const initrd = fs.readFileSync(path.join(repo, "releases/initramfs/initramfs.cpio.gz"));

function run(threshold) {
  seed = 42;
  let console_ = "";
  const m = new mod.WasmLinux(256, kernel, initrd, "", (b) => { console_ += Buffer.from(b).toString("latin1"); }, false);
  m.setFastInterpreter(true);
  m.setTurbo(true);
  if (threshold > 0) m.enablePageUnits(threshold);
  let retired = 0;
  const t0 = process.hrtime.bigint();
  while (retired < N) {
    const r = m.runChunk(Math.min(500_000, N - retired));
    retired += Number(r.retired) || 0;
    if (r.done) break;
  }
  const ms = Number(process.hrtime.bigint() - t0) / 1e6;
  const stats = threshold > 0 ? m.pageUnitStats() : null;
  const digest = m.stateDigest();
  m.free();
  return { threshold, retired, digest, ms: Math.round(ms), stats, tail: console_.slice(-160) };
}

const base = run(0);
console.log(JSON.stringify({ ...base, tail: undefined }));
// The interpreter must reproduce itself first, or the comparison below means nothing.
const again = run(0);
console.log(`interpreter rerun: ${again.digest === base.digest ? "REPRODUCIBLE" : "NOT REPRODUCIBLE"}`);
if (again.digest !== base.digest) process.exit(2);
console.log(`console tail: ${JSON.stringify(base.tail)}`);
let ok = true;
for (const t of thresholds) {
  const r = run(t);
  const same = r.digest === base.digest && r.retired === base.retired;
  const engaged = (r.stats?.retired ?? 0) > 0;
  console.log(JSON.stringify({ ...r, tail: undefined }));
  console.log(`threshold ${t}: ${same ? "MATCH" : "DIFFERENT"}${engaged ? "" : " (units retired nothing)"}`);
  if (!same || !engaged) ok = false;
}
console.log(ok ? `EQUIVALENT (${N} instructions)` : "NOT EQUIVALENT");
process.exit(ok ? 0 : 1);
