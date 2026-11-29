// Roadmap capability manifest for the demo's "Roadmap progress" panel (E1-T30, demo follow-up).
//
// The panel answers one question at a glance: how far along the 9-epic roadmap are we, and
// which capabilities are *proven*? Each capability carries a status and its evidence. Where a
// capability maps to a group of live riscv-tests binaries (`group`) — optionally narrowed by a
// substring (`filter`) — main.js RE-DERIVES its status from the browser suite results after a
// run, so the panel is a live conformance dashboard, not a static claim. Capabilities with no
// `group` (MMU, differential compliance) cite the offline evidence that proves them (RISCOF vs
// the RISC-V Sail model, CI), since they aren't exercised by the machine-mode -p suite.
//
// status: "verified" (green) · "partial" (amber) · "pending" (gray). Live wiring may promote a
// static row to "verified"/"live" or flag "regressed" (red) if a bound group fails in-browser.

export const ROADMAP = [
  {
    epic: "E0",
    title: "Ignition",
    status: "done",
    blurb: "RV64 core, decoder, ELF/HTIF, differential harness, browser demo.",
    caps: [
      { name: "RV64I base decode + execute", status: "verified", evidence: "rv64ui-p suite", group: "rv64ui-p" },
      { name: "ELF64 loader + HTIF tohost exit", capstone: true, status: "verified", evidence: "boots every -p binary + hello.elf" },
      { name: "Byte-exact differential vs reference", status: "verified", evidence: "Spike/Sail trace match (CI)" },
      { name: "Browser demo (this page) + wasm", status: "verified", evidence: "native == node-wasm == browser" },
    ],
  },
  {
    epic: "E1",
    title: "The Machine",
    status: "done",
    blurb: "Privileged ISA: traps, CSRs, MMU (Sv39/48/57), PMP, atomics, FP — RISCOF 395/0 vs Sail.",
    caps: [
      { name: "M extension — mul / div / rem", status: "verified", evidence: "rv64um-p suite", group: "rv64um-p" },
      { name: "A extension — LR/SC + AMO", status: "verified", evidence: "rv64ua-p suite", group: "rv64ua-p" },
      { name: "F — single-precision float", status: "verified", evidence: "rv64uf-p suite", group: "rv64uf-p" },
      { name: "D — double-precision float", status: "verified", evidence: "rv64ud-p suite", group: "rv64ud-p" },
      { name: "C — compressed instructions", status: "verified", evidence: "rv64uc-p suite", group: "rv64uc-p" },
      { name: "Machine traps + Zicsr CSR file", status: "verified", evidence: "rv64mi-p csr/mcsr/scall/sbreak", group: "rv64mi-p", filter: ["csr", "scall", "sbreak", "illegal"] },
      { name: "Zicntr counters (cycle/time/instret)", status: "verified", evidence: "rv64mi-p-zicntr", group: "rv64mi-p", filter: ["zicntr"] },
      { name: "PMP — 64 entries, WARL, NAPOT/TOR", status: "verified", evidence: "rv64mi-p-pmpaddr + RISCOF pmpm 64-region", group: "rv64mi-p", filter: ["pmpaddr"] },
      { name: "Misaligned scalar load / store", status: "verified", evidence: "rv64mi-p *-misaligned + ma_addr/ma_fetch", group: "rv64mi-p", filter: ["misaligned", "ma_addr", "ma_fetch"] },
      { name: "Scalar memory across virtual-page boundaries", status: "partial", evidence: "E5.5-T02a Sv39 separated-frame regression", group: "rv64mi-p", filter: ["misaligned-virtual-pages"] },
      { name: "Debug triggers — mcontrol (tdata)", status: "verified", evidence: "rv64mi-p-breakpoint", group: "rv64mi-p", filter: ["breakpoint"] },
      { name: "Sv39 / Sv48 / Sv57 paging + software TLB", capstone: true, status: "verified", evidence: "RISCOF 395/0 vs Sail (vm_sv39/48/57)" },
    ],
  },
  {
    epic: "E2",
    title: "First Light",
    status: "done",
    blurb: "OpenSBI firmware, device tree, SBI console, virtio-blk — a real Linux kernel boots to a UART shell in the browser.",
    caps: [
      { name: "Machine platform + FDT device tree", status: "verified", evidence: "generated DT boots OpenSBI + Linux (E2-T01…T05)" },
      { name: "OpenSBI firmware boot (M→S handoff)", status: "verified", evidence: "OpenSBI → S-mode kernel handoff in-browser" },
      { name: "SBI base + debug-console + timer + IPI", status: "verified", evidence: "SBI console login + timer interrupts live" },
      { name: "virtio-blk + kernel boot to shell", capstone: true, status: "verified", evidence: "Alpine ext4 rootfs boots to a shell (#84) — try it in the Terminal tab" },
    ],
  },
  {
    epic: "E3",
    title: "Civilization",
    status: "done",
    blurb: "Lazy HTTP-fetched disk images, bounded block cache, copy-on-write + IndexedDB-durable overlay, virtio-net, honest flush, multi-tab safety — a persistent, networked filesystem.",
    caps: [
      { name: "Chunked disk image format", status: "verified", evidence: "cold-cache byte-identical rebuild + 92-chunk real-boot profile (E3-T01/T11)" },
      { name: "Lazy HTTP range chunk boot", status: "verified", evidence: "Alpine boots pulling ~1.2% of a 512 MB image on demand (E3-T02, #88)" },
      { name: "Bounded block cache + prefetch", status: "verified", evidence: "CLOCK cache + pinning + prefetch (E3-T03, #90)" },
      { name: "Copy-on-write overlay", status: "verified", evidence: "4 KiB CoW blocks + base-binding + write-park (E3-T04, #92)" },
      { name: "IndexedDB durable overlay — survives reload", capstone: true, status: "verified", evidence: "guest writes SURVIVE a tab reload: write→sync→reload→reboot→cat proven in-browser (E3-T05, #95)" },
      { name: "virtio-net device", status: "verified", evidence: "eth0 acceptance: native 828s + browser 15.8 min (E3-T13, #96/#98)" },
      { name: "Honest FLUSH barrier + crash safety", status: "verified", evidence: "barrier seam; 2 tab-kills survived 53 min crashtest (E3-T08, #100)" },
      { name: "Multi-tab writer lock + RO takeover", status: "verified", evidence: "20/20 race + RO-guest/EROFS/takeover, staggered-boot evidence (E3-T09, #102)" },
      { name: "Storage quota + honest per-image reset", status: "verified", evidence: "50 MiB real-IDB abort → Retry / guest IOERR / clean recovery / typed reset (E3-T10)" },
      { name: "User-mode network (slirp + smoltcp NAT)", status: "verified", evidence: "browser Alpine TCP/UDP through the relay (E3-T14); one real WS multiplexes 3 flows with a stalled reader + 100 MiB SHA-256 match, and transport drop reaps 500 real sockets (E3-T16)" },
      { name: "Zero-config Alpine DHCP + DNS", status: "verified", evidence: "stock Alpine leases 10.0.2.15/24; native OS DNS + browser DoH, cache, failure, renewal, and UDP→TCP fallback (E3-T15)" },
      { name: "Tailscale TCP transport", status: "verified", evidence: "stock Alpine reaches a tailnet-only TCP peer as the browser node; 1 GiB SHA-256 exact with bounded stalled-reader backpressure (E3-T17)" },
      { name: "Tailscale UDP transport", status: "verified", evidence: "tailnet echo preserves zero-length, maximum, and back-to-back datagram boundaries (E3-T17)" },
      { name: "Tailscale MagicDNS", status: "verified", evidence: "stock Alpine resolves a tailnet peer through 10.0.2.3 via the active browser IPN (E3-T17)" },
      { name: "Tailscale exit-node routing", status: "verified", evidence: "stock Alpine HTTPS succeeds through the selected exit node and fails closed with no exit route (E3-T17)" },
      { name: "Network provider lifecycle + relay policy", status: "verified", evidence: "one-shot Headscale provisioning, restore/logout + allow/deny ACL proof; Origin-bound relay tokens, post-DNS SSRF policy, and shared abuse budgets (E3-T19)" },
      { name: "Bounded host/guest file-transfer agent", status: "verified", evidence: "static riscv64 WVFT agent installed in Alpine; real guest upload/download, timeout cleanup, and restart recovery (E3-T21b2c)" },
      { name: "Streaming browser file-transfer UI", status: "verified", evidence: "100 MiB each direction with matching SHA-256, <32 MiB heap growth, bounded two-flow scheduling, cancellation, and hostile-input browser proof (E3-T21c)" },
    ],
  },
  {
    epic: "E3.5",
    title: "OCI Workloads",
    status: "next",
    blurb: "Pull real riscv64 container images, verify digests, run them with a tiny runner — layers cached in browser storage across reloads.",
    caps: [
      { name: "OCI image importer (pull + verify + unpack)", status: "verified", evidence: "wasm-vm oci unpack — digest-verifies every blob; escape/gzip-bomb hardened (#106)" },
      { name: "Container kernel audit (namespaces/cgroups/overlayfs)", status: "verified", evidence: "config matrix =y + in-guest container-smoke.sh 9/9 (#107)" },
      { name: "Native OCI sideload (Docker Hub/ghcr/quay/gcr, gzip+zstd)", status: "verified", evidence: "pull any v2 registry into a runnable bundle (#109/#111/#112)" },
      { name: "Container matrix — pipeline is image-generic", capstone: true, status: "verified", evidence: "9/9 riscv64 images incl. postgres:18 (8483-entry bundle, RISC-V ELFs) (#110)" },
      { name: "oci validate — bundle preflight (no boot)", status: "verified", evidence: "native runnability checks, CI-gated (#113)" },
      { name: "Tiny OCI runner (wvrun)", status: "partial", evidence: "core done: unshare+overlay+pivot_root+exec (#108) — booted in-guest run pending" },
      { name: "Guest Docker image catalog + detached Run", status: "verified", evidence: "E3.5-T05f2: Images reads /opt/containers/index.json, Inspect shows guest bundle metadata, and Run reports the guest wvrun identity or typed rejection" },
      { name: "Guest Docker container list + lifecycle actions", status: "verified", evidence: "E3.5-T05f3: Containers reconciles wvrun ps -a after Run, Stop, Remove, Restart, reload, external stop, and malformed-output errors" },
      { name: "Guest Docker logs streaming + cancellation", status: "verified", evidence: "E3.5-T05f4: Logs follows guest wvrun logs -f, cancels cleanly on close/navigation/Stop, and releases the shared RPC tty without duplicate lines" },
      { name: "Guest Docker interactive Exec pane", status: "verified", evidence: "E3.5-T05f5: Exec drives wvrun exec -it inside the selected container, preserves container provenance, and fails closed for exited or absent targets" },
      { name: "Guest Docker lifecycle integration", status: "verified", evidence: "E3.5-T05f6: Docker composes guest catalog, Run, Containers, Logs, Exec, Stop, and honest degraded/failure paths" },
      { name: "Docker-tab instant resume", status: "verified", evidence: "E3-T12e: visible Save resume state, durable overlay generation, reload continuation, and stale-snapshot cold-path labeling" },
      { name: "Frozen offline boot + resume", status: "verified", evidence: "E3-T24d: cached app shell, coherent snapshot path, typed recovery states, and isolation-header preservation" },
      { name: "Online/offline cross-origin isolation", status: "verified", evidence: "E3-T26a: COOP/COEP/CORP/CORS contract, SharedArrayBuffer isolation, and fail-closed header regression coverage" },
      { name: "Digest-deduped layer cache, reload-proof", status: "pending" },
    ],
  },
  {
    epic: "E4",
    title: "Acceleration",
    status: "in-progress",
    blurb: "Fast interpreter and bounded JIT paths are proven; the whole-machine worker is the demo default, with JIT enabled on isolated pages. Strict restored-Node acceleration remains E4-T34 work.",
    caps: [
      { name: "Fast predecoded interpreter", status: "verified", evidence: "E4-T30: exact-entry hit path, differential corpus, and live busybox proof" },
      { name: "Compact cached integer execution", status: "verified", group: "rv64u", filter: ["rv64ui-p-", "rv64um-p-"], evidence: "E5.5-T03bf verified: cached integer loops improve ~20% native and ~10% browser on M4 Max. Shared arithmetic semantics, literal edge cases, guest trace/state parity and independent alias/wrap attacks pass. Real-workload timings and small legacy/JIT regressions are recorded in the task evidence." },
      { name: "Direct JIT memory imports", status: "verified", group: "rv64u", filter: ["rv64ui-p-lb", "rv64ui-p-lh", "rv64ui-p-lw", "rv64ui-p-ld", "rv64ui-p-sb", "rv64ui-p-sh", "rv64ui-p-sw", "rv64ui-p-sd", "rv64ua-p-"], evidence: "E5.5-T03bg verified: direct wasm imports improve atomic loops 20–38% and forced translation-miss loops 2.5×. Literal/reference state, signatures, faults, reservations, lifetime, growth and independent sabotage checks pass. Real BusyBox timings are approximately neutral; no 300-MIPS desktop claim." },
      { name: "Exact bounded JIT work + retirement", status: "verified", evidence: "E4-T31: budgets, traps, counters, trace gating, CLI, and Wasm wrapper" },
      { name: "Single-precision FP moves", status: "partial", group: "rv64uf-p", filter: ["move"], evidence: "Live ISA move suite; E5.5-T03t adds integer-only JIT moves with separate native/browser state proof. Desktop response remains unresolved." },
      { name: "Floating-point memory transfers", status: "partial", group: "rv64u", filter: ["ldst"], evidence: "Live F/D memory suites; E5.5-T03u adds checked JIT FP transfers, exact faults and page permissions. Desktop response remains unresolved." },
      { name: "Floating-point comparisons", status: "partial", group: "rv64uf", filter: ["fcmp"], evidence: "Live single-precision comparison suite; E5.5-T03v adds JIT comparisons with exact sticky flags and precise exits. Desktop response remains unresolved." },
      { name: "Floating-point addition and multiplication", status: "partial", group: "rv64uf", filter: ["fadd"], evidence: "Live single-precision add/mul suite; E5.5-T03w keeps FADD.S/FMUL.S compiled through the integer-only software helper with precise rounding and flags. Desktop response remains unresolved." },
      { name: "Integer-to-float conversions", status: "partial", group: "rv64uf", filter: ["fcvt_w"], evidence: "Live single-precision conversion suite; E5.5-T03x compiles FCVT.S.W/WU/L/LU through the existing software rounding backend with full integer input bits and precise exits. Desktop response remains unresolved." },
      { name: "Float-to-word conversions", status: "partial", group: "rv64uf", filter: ["fcvt_w"], evidence: "Live single-precision conversion suite; E5.5-T03y compiles FCVT.W.S/WU.S through the existing software backend with exact clipping, rounding, flags and RV64 word sign extension. Desktop response remains unresolved." },
      { name: "Single-precision division", status: "partial", group: "rv64uf", filter: ["fdiv"], evidence: "Live single-precision division suite; E5.5-T03z compiles FDIV.S through the existing software backend with exact rounding, flags and source boxing. Desktop response remains unresolved." },
      { name: "Single-precision fused multiply-add", status: "partial", group: "rv64uf", filter: ["fmadd"], evidence: "Live single-precision fused suite; E5.5-T03an compiles FMADD.S through a software helper with one rounding, flags and three-source boxing. E5.5-T03ao calls all five pure FP helpers through direct WASM imports. Desktop response remains unresolved." },
      { name: "Bulk JIT state handoff + bounded browser handles", status: "verified", evidence: "E4-T33: one 568-byte transfer each way; exact fault state; 4,096-cycle externref/eviction stress. E5.5-T03be: 10,598-mask oracle and paired browser measurements; six register-commit candidates failed the repeatable speed gate. Production runtime restored unchanged; no additional speedup claimed." },
      { name: "Default whole-machine Web Worker", status: "verified", evidence: "E4-T32: fresh verifier held exact raw-frame Node matrix plus unchanged browser/rr proof" },
      { name: "Bounded multi-target JALR return PIC", status: "verified", evidence: "E4-T37: four-way same-set Node parity, hysteretic replacement, generated EXEC-TLB authority, fuel, invalidation, and telemetry proof" },
      { name: "JIT residency policy ledger", status: "verified", evidence: "E4-T38: identical Node fixture compared repack-off, cap-256, and cap-1024 with pause, churn, residency, fusion, and retirement-share metrics" },
      { name: "Compiled entry-path cost ledger", status: "verified", evidence: "E4-T39: exact restored-Node controls separate state-copy, table-dispatch, authority, memory-split, and device-boundary terms" },
    ],
  },
  {
    epic: "E5",
    title: "The Window",
    status: "in-progress",
    blurb: "virtio-snd guest playback and virtio-gpu — sound and pixels on screen.",
    caps: [
      { name: "Virtio input pointer routing", status: "partial", evidence: "E5-T14a/b: deterministic tablet/mouse devices with browser mode routing" },
      { name: "Virtio-snd guest playback path", status: "verified", evidence: "E5-T19d: real MMIO controlq/txq assembly, paced capture, malformed recovery, and STOP/START proof" },
      { name: "Audio autoplay unlock + pre-unlock pacing", status: "verified", evidence: "E5-T20d: visible muted state, idempotent click/keydown resume, bounded clock-rate discard, and retryable rejection" },
      { name: "Guest PCM → AudioWorklet capture", status: "verified", evidence: "E5-T20e: WasmLinux ring attachment, 48/44.1 kHz rate truth, 30-second sample/digest proof, measured latency, and starvation recovery" },
      { name: "Config-gated virtio-snd microphone advertisement", status: "verified", evidence: "E5-T21b: creation-time enableMic gate, fixed 48 kHz INPUT metadata, reset/recreation fixture, and Chromium construction proof" },
      { name: "Microphone capture SAB ring + AudioWorklet producer", status: "verified", evidence: "E5-T21c: reversed SPSC publication, bounded 128-frame quanta, mono/stereo conversion, 44.1/48 kHz pacing, and Chromium AudioWorklet proof" },
      { name: "Lazy microphone permission + silence fallback", status: "verified", evidence: "E5-T21d: PCM_START-gated getUserMedia, delayed grant, denial/no-device, mute/end revocation, eventq notification, and retry lifecycle proof" },
      { name: "Guest microphone capture + WAV/FFT proof", status: "verified", evidence: "E5-T21e: exact 48/44.1 kHz WAV duration and 440 Hz loopback peak, privacy silence, revocation/retry, hostile periods, full duplex, and clean Chromium transcript" },
      { name: "End-to-end virtio-console guest agent channel", status: "verified", evidence: "E5-T23e: T17 named-port boot, HELLO/PING/NAK, 10k flow-control bound, restart/re-negotiation, serial isolation, framing, and browser proof" },
      { name: "Bidirectional clipboard sync", status: "verified", evidence: "E5-T24d: Chromium guest↔host round trips, exact UTF-8/CRLF and 256 KiB bounds, 100-copy echo attack, focus privacy, permission staging, and guest helper recovery" },
      { name: "virtio-gpu control + resource queues", status: "verified", evidence: "E5-T07a: native Linux fbcon controlq trace with EDID, resource, scanout, and queue-progress evidence" },
      { name: "Scanout transfer + flush", status: "verified", evidence: "E5-T07b: cold Chromium fbcon frame on the production Canvas2D sink with serial DRM/fbdev markers" },
      { name: "Linux partial GPU updates", status: "partial", evidence: "E5.5-T03at: correct the first source byte for Linux partial transfers; literal SG, queued-command and browser response verification in progress. Desktop responsiveness remains unresolved." },
      { name: "tty0 fbcon damage rectangles", status: "verified", evidence: "E5-T07c: cold Chromium echo hello proof with independent readback reference and partial flush trace" },
      { name: "fbcon native parity and stress", status: "verified", evidence: "E5-T07d: native null-sink fixture parity, one-million-byte tty0 write, 100 VT switches, delayed Chromium readback, and reload cleanup" },
      { name: "Display/serial host chrome + PNG/WebM capture", status: "verified", evidence: "E5-T08: Chromium 131 + Firefox 132 live view toggle, reserved hotkey, readback-checked PNG, bounded WebM, and 50-toggle proof" },
      { name: "EDID / display info", status: "verified", evidence: "E5-T04: decoder-checked 128-byte EDID 1.4 blocks, dynamic pmode/EDID regeneration, negotiated GET_EDID, and coalesced display config IRQs" },
      { name: "Browser display hotplug bridge", status: "verified", evidence: "E5-T22a: fresh verifier held actual direct/worker mode requests, 2,006 EDID samples, atomic rejection and old-resource invariance. Guest compositor resize remains T22c-d. Try display-hotplug.html." },
      { name: "Monitor mode survives guest GPU reset", status: "verified", evidence: "E5-T22e: native and actual-Wasm guest resets preserve monitor EDID while clearing resources, IRQs and stale queues; independent reset/reconfiguration attack and built 126/0 demo verified." },
      { name: "Viewport/DPR resize and stale-frame letterboxing", status: "verified", evidence: "E5-T22b independently verified: DPR 1/1.5/2, both browser backends, coalesced matching-frame repaint. Diagnostic at display-resize.html; actual guest mode adoption remains T22c-d." },
      { name: "Guest desktop in-place mode changes", status: "in-progress", evidence: "E5-T22c: pinned Weston DRM/pixman adapter and independent Wayland/EDID observer. Real client survival and release-to-frame timing are under test at desktop-resize.html; no performance verdict yet." },
      { name: "Bounded S/U cached-code permission work", status: "verified", evidence: "E5-T22f independently verified: unchanged-PMP S/U transitions perform zero cached-code audits; M-mode, revision revocation, PTE/PMP isolation, native/actual-Wasm parity, seeded attacks, and sabotage checks held. E5-T22c timing remains separate." },
      { name: "Profile-gated browser-JIT entry timing", status: "verified", evidence: "E5-T22g independently verified: profiling-off compiled Workers retain structural entry counters with zero performance.now() reads, profiling toggles and executor replacement preserve the gate, Chromium/Firefox fixed-retirement state parity holds, zero-time/off-replacement attacks pass, and the unchanged v7 desktop remains unprofiled. E5-T22c's separate two-second gate remains blocked." },
      { name: "Hardware cursor plane mode/lifecycle", status: "verified", evidence: "E5-T15d: independent checkerboard/hotspot, transform-only 500 Hz MOVE, delayed-present coalescing, oversize fallback, hide, and lifecycle proof" },
      { name: "Desktop cold boot — wallpaper/panel/WM menu", status: "verified", evidence: "E5-T18e: manifest-rebuilt image, 25 cache-disabled local Chromium boots plus warm prime/reload; real cursor and Terminal, all worker fetches observed, fresh verifier sign-off" },
      { name: "Desktop Terminal launcher + T12 keyboard", status: "verified", evidence: "E5-T18b: local Chromium menu/open/type/close proof" },
      { name: "Omarchy full-screen desktop and fresh warm launch", status: "in-progress", evidence: "E5.5-T03c verifies coherent SDR snapshot rendering and host-side viewport fitting. E5.5-T03e verifies hash-checked persistent boot-file caching and accurate restore phases, including zero boot-artifact downloads on production reload. Guest sessions remain ephemeral. E5.5-T03a is blocked on the pending T03d input-latency remedy; responsive desktop and guest modesets are not yet verified." },
      { name: "Desktop cursor alignment + DPR hit-testing", status: "verified", evidence: "E5-T18c: four fresh local Chromium contexts, two window cycles each, exact guest cursor alignment and boundary hit-tests at DPR 1 and 2" },
      { name: "Desktop snapshot reload + interaction round-trip", status: "in-progress", evidence: "E5.5-T03al bounds snapshot container allocation for the 1 GiB Omarchy guest. E5.5-T07 verifies streamed software warm restore without the expanded JavaScript snapshot copy; physical iPhone compatibility remains unverified. E5-T26f still requires Chromium save/reload/restore, keyboard, drag, cursor and gesture-audio proof; desktop responsiveness remains unresolved." },
      { name: "Opt-in desktop monotonic clock", status: "verified", evidence: "E5-T26i: real worker rdtime and restore/pause lifecycle verified; measured wall mode did not improve interaction latency, so icount remains the default" },
      { name: "Deterministic guest timer-rate selection", status: "verified", evidence: "E5-T26j: explicit divider and real-worker restore verified. E5.5-T03bd adds paired host-time measurements and clock/phase/resume oracles. Four clock candidates failed the browser speed gate against the current runtime and were discarded; no additional speedup is claimed. The timer-rate experiment was negative; default ten and F's two-second requirement remain unchanged." },
      { name: "Bounded decoded-block cache selection", status: "verified", evidence: "E5-T26k: strict 4096/16384 selection, coherent restore and Chromium comparison verified; fewer decoded builds did not satisfy F, so default 4096 and the two-second requirement remain unchanged" },
      { name: "Live priority for pending JIT compilation", status: "verified", evidence: "E5-T26l: real cross-pump priority, stale-byte safety, fixed budgets and independent clone/sabotage verified; new browser screen still fails F at 4727.945 ms, so its two-second gate remains unchanged" },
      { name: "Measured desktop drag FPS + bottleneck attribution", status: "in-progress", evidence: "E5-T25b: five real Foot-window drag runs with drawn-present, guest-instruction, transfer, and present buckets" },
      { name: "Measured focused-key input-to-photon latency", status: "in-progress", evidence: "E5-T25c: 100 post-warm-up focused key trials, first intersecting drawn damage, rAF/vsync bound, histogram, and 100 ms delay calibration" },
      { name: "Shared Replay Chrome + Node 26 desktop, one-download boot", status: "verified", evidence: "E5-T34a/b/c: the minimal read-only sway image (446 MiB raw) boots in the browser from one 181 MiB .img.gz request with zero chunk/Range requests; Replay Chrome 108 (riscv64, unbundled driver) passes smoke.html beside a Node 26 terminal answering a DOM-typed command, on the live site; privacy guard clean; fresh verifier sign-off. Chrome 157 awaits Replay's uplift (E5-T32b)." },
      { name: "Replay desktop warm resume after its download", status: "verified", evidence: "E5-T34e: a RAM/device snapshot (119 MiB compressed) of the read-only Replay desktop, bound to image/kernel/RAM/device layout/wasm build, downloads alongside the whole-image prefill; the live desktop is usable ~2 s after the downloads finish (cold boot ~160 s). Restored session proven live (Chrome Run again -> PASS #2, DOM-typed Node nonce -> v26.13.1); every mismatched or corrupt snapshot cold-boots; fresh verifier sign-off." },
      { name: "Replay desktop interaction speed (turbo run loop)", status: "verified", evidence: "E4-T40a/b: timed with real DOM input against canvas pixels. The desktop runs interpreter-only through a whole-block turbo loop that defers per-instruction bookkeeping: a click's result paints in about 0.45-0.5 s (was 1.5-2.0 s), a key echoes in about 45 ms (was 85 ms), node -e returns in about 5.5 s (was 14 s) and CPU-bound loops run about 2.5x faster. The loop reproduces the committed boot digests and 2 billion desktop instructions bit-for-bit against the ordinary interpreter; 17 guest-program tests compare the two after every run call; two fresh verifier rounds. The first use of a program in a session is still slow (cold disk reads): E5-T34g." },
      { name: "Replay desktop first-use speed (disk reads served at once)", status: "verified", evidence: "E5-T34g: the whole image is already in host memory, but a read of a part not yet in the block cache used to wait for the end of a 500,000-instruction run slice while the guest spun idle. The block backend now takes such a chunk from the prefill at once, hash-verified as before. First node run of a session: about 6.6 s (was 27 s); first click: about 0.5 s (was 1.0-1.8 s); zero disk waits. A corrupt image is still a reported permanent failure with no network fallback; fresh verifier sign-off." },
      { name: "Replay desktop decoded cache sized to a click's working set", status: "verified", evidence: "E4-T40d: a worker CPU profile showed one click in Chrome running through about 200,000 distinct code blocks while the decoded-block cache held 16,384, so 300,000-380,000 blocks were decoded again on every click. The Replay desktop now selects 262,144 entries. Committed bundle, four interleaved A/B pairs: click result about 455 ms to 380 ms (16% lower pooled, 14-24% per pair), move-and-click about 425 ms to 280 ms (32% lower), node -e about 5.4 s to 4.8 s, key echo unchanged; block decodes per session 15x fewer. Guest execution is bit-identical at 4096, 16384 and 262144 entries (2 and 3.14 billion desktop instructions). Cost: about 53 MB more host memory at the roughly 53% occupancy a session reaches, about 100 MB if every slot fills. Fresh verifier sign-off." },
      { name: "Replay desktop keeps real time while idle and lets its worker sleep", status: "verified", evidence: "E5-T37a/b: under the retire-count clock an idle guest's wfi jumped guest time to the next timer, so an idle desktop ran about 12 guest seconds per real second with the worker pegged in its run loop. The Replay desktop now runs the paced clock: a waiting wfi ends the run slice and reports the wait (core, E5-T37a, verified over five rounds), and the loader sleeps that long, at most 50 ms, waking at once for input (E5-T37b, two fresh verifier rounds). Committed bundle, two interleaved fresh loads a side: at idle the worker is inside run slices 10% of wall time (was 99.8%) and guest time runs at 0.97x real (was 11.9x); the first verifier's own loads agree (9.5%, 0.98x) and the browser process that owns the worker uses 15% of a core against 105%. A click's result paints in about 265 ms (was about 345 ms, 23% lower pooled over 16 clicks a side) because periodic guest work no longer runs twelve times too often; key echo about 47 ms against about 44 ms. The first minute after the desktop appears is not idle (Chrome's start-up timers now take their real time), and sessions with networking, audio or an RTC alarm are unmeasured (E5-T37c). ?pace=0 restores the old clock." },
      { name: "Replay desktop generation 5: sway copies opaque windows instead of filling and blending them", status: "verified", evidence: "E4-T40c1/E5-T46: profiling showed most of a click was sway's pixman work — filling the background and alpha-blending Chrome's whole window on every frame, because sway 1.9 draws with its own renderer whatever a window's opacity. sway is now patched (built for riscv64 against Ubuntu 24.04's libraries) to copy fully opaque surfaces and leave the background unfilled under them, except while a layout change is in flight; Chrome runs with server-side decorations so its window is opaque. Same bundle against generation 4: click result about 195 ms (was about 235), instructions per click 20.7 M (26.1 M); patched and stock sway draw identical frames across tabbed, stacked, fullscreen, floating, menus, translucency and in-flight resizes (fresh verifier sign-off, two rounds)." },
      { name: "Replay desktop generation 6: a kernel without the RISC-V defconfig's debugging", status: "verified", evidence: "E5-T47: the guest kernel ran with DEBUG_VM, lock and list debugging, SLUB_DEBUG and SCHED_DEBUG compiled in, and Node's start-up is mostly kernel. The Replay desktop now boots its own build of the same 6.6.63 kernel with those off (configs/wasm-vm-nodebug.config; other guests keep theirs), with a warm snapshot captured on it. Same bundle against generation 5, interleaved: node -e about 1.23 s (was about 1.30), click and key echo unchanged; fresh verifier sign-off. (Disabling the memory cgroup as well measured slower and was dropped.)" },
      { name: "Compiled code pages on the Replay desktop", status: "partial", evidence: "E4-T40c4: the hottest physical code pages (131072 block entries) are compiled to one WebAssembly function each, installed in the emulator's own function table and chained page to page; atomics compile in (E4-T40c9). Default on for the Replay desktop (`?pages=0` turns it off). Same bundle: click about 150 ms against about 165 ms with the interpreter, node -e about 0.82 s against about 1.18 s; the shipped wasm under V8 reaches the interpreter's exact state digest (tools/perf/browser-units-digest.mjs). Awaiting verifier sign-off." },
      { name: "Replay desktop generation 4: Node starts from its built-in snapshot and code cache", status: "verified", evidence: "E5-T45a/E5-T45b: the guest's Replay Node 26 was cross-built without its built-in startup snapshot or code cache, so every built-in module was compiled from source on first use (fetch alone cost about 245 M guest instructions). The generator, a riscv64 binary, now runs inside wasm-vm itself and the build embeds its output; the per-boot user-land snapshot (E5-T41a) is gone. Guest seconds: node -e 0 0.83 -> 0.28, a first fetch of https://example.com 2.05 -> 0.98, eight common built-ins 1.19 -> 0.38." },
      { name: "Replay desktop online: Chrome and Node reach the internet through the Cloudflare relay", status: "verified", evidence: "E5-T43f: the page asks the public relay (E5-T43a, a Cloudflare Worker in front of wvrelay) for a short-lived token and boots the desktop with its network on; the guest's TCP/UDP goes over one WebSocket, DNS over DoH. No token, no network: the desktop runs offline and says so; ?net=0 turns it off. The image now carries NSS's root certificates, without which Chrome refused every HTTPS site." },
      { name: "Replay desktop generation 3: the guest takes a DHCP lease, and Chrome stays quiet online", status: "verified", evidence: "E5-T43c/E5-T43e: the guest brings up eth0 by DHCP in the background (READY not delayed; harmless with no NIC or no DHCP server) and its warm snapshot is captured on the slirp network, so it resumes holding its lease, ready for E5-T43f to turn networking on through the Cloudflare relay. Online, Chrome had been calling Google at startup (sign-in, search preconnect, network time, cast discovery); quiet-Chrome flags and a managed policy leave only its sign-in check, and the capture waits until no TCP connection is open. Snapshot 136.7 MB (generation 2: 134.1 MB). Committed bundle, interleaved against generation 2: key echo and idle unchanged, click result and node -e about 2-3% slower (inside the load-to-load spread; fresh verifier sign-off)." },
      { name: "Replay desktop generation 2: Node starts from a snapshot, the pointer is a hardware cursor", status: "verified", evidence: "E5-T41a/E5-T41b (E5-T36a/b underneath): Replay Node 26 has no built-in startup snapshot, so every node start ran its whole JavaScript bootstrap; the guest now builds one at boot and starts node from it (0.32 guest s for node -e 0, was 0.80). The session runs on legacy KMS, so the pointer is virtio-gpu's cursor plane, drawn by the host as a CSS cursor with an inferred hotspot, not a picture painted into each frame. The warm snapshot is captured after the Node snapshot and compacted: 134.1 MB (generation 1: 124.6 MB); the first node of a resumed session reads nothing from the disk for 12 of 15 kinds of first command tried (not a worker thread, a REPL writing to the terminal, or a locale not warmed). Committed bundle, two interleaved loads a side against generation 1: node -e to prompt about 1.67 s (was 4.86 s), idle worker time in run slices 1.2% (was 10%), click result and key echo unchanged (about 260 ms, 43 ms); the desktop is usable about 1.8 s after its downloads. On the published desktop the pointer the user steers is the guest's own cursor image drawn by the browser: over the page body, the button and the terminal the hotspot is (1,1), (9,4) and (4,8) and the guest pixel under it is the one the page sent (E5-T36c, 18 of 18 reads; no pointer painted into the frame). Fresh verifier sign-off for each task; a cursor image larger than 64x64 draws no pointer on this session (E5-T36d)." },
      { name: "Coalesced display flushes paint all of their damage", status: "verified", evidence: "E5-T35a: the presenter keeps one pending frame per animation frame and used to paint only the newest flush's rectangle, so a region flushed just before it (a button repaint followed by a cursor flush) could stay stale on the canvas until something else covered it. Queued damage is now unioned with the newest rectangle. Unit-tested (the old code fails the new cases) and fuzzed by a fresh verifier; one rarer case, a resource that changes size twice between paints, is filed as E5-T35b." },
      { name: "Bounded desktop recovery + tty1 fallback", status: "verified", evidence: "E5-T18d: three distinct rendered compositor attempts, bounded crash budget, and visible tty1 fallback in two fresh local Chromium boots; fresh verifier sign-off" },
    ],
  },
  {
    epic: "E6",
    title: "Transcendence",
    status: "partial",
    blurb: "Qualified browser GPU rendering for Omarchy; context-loss recovery and multi-hart SMP remain in progress.",
    caps: [
      { name: "Original indexed draw hints", status: "verified", evidence: "E6-T11d68: independently verified original Quickshell indexed starts, retained offsets, primitive restart, physical pixels, refusal guards and full pristine clone. Full default Omarchy rendering remains E6-T11d." },
      { name: "Original GLES queries", status: "verified", evidence: "E6-T11d69a/b: real boolean occlusion and logical transform-feedback counts independently verified through original guest result buffers and actual Mesa GLES. Full default Omarchy remains E6-T11d." },
      { name: "Native multisample resolve", status: "verified", evidence: "E6-T11d67: independently verified original fenced BLIT, actual two/four-sample GPU storage, sample-weighted byte budgets, literal depth/color resolves and partial-edge pixels; real guest Mesa and pristine-clone acceptance passed." },
      { name: "Original fragmented GPU backing", status: "verified", evidence: "E6-T11d70: independently verified original native/physical DMA and pristine clone; production admits up to16384 original backing segments with bounded RAM, byte budgets and failure atomicity; historical private256 remains unchanged." },
      { name: "Keyboard waits across guest idle", status: "verified", evidence: "E6-T11d71: independently verified original keyboard lifecycle, normal retirement, idle waits, stock desktop input and pristine production evidence." },
      { name: "Host-paced guest idle", status: "verified", evidence: "E6-T11d73: independently verified native/Wasm idle ceilings, busy JIT timing, pause/restore, keyboard and GPU waits, with pristine-clone evidence. Production keyboard integration is tracked separately." },
      { name: "Interactive desktop time", status: "verified", evidence: "E6-T11d72: independently verified original keyboard ABI, host-paced idle selection, stock typing and pause/resume. Busy execution retains instruction-based time; the final ordinary worker and pristine clone are recorded." },
      { name: "GPU frame continuity", status: "verified", evidence: "E6-T11d74d1 independently verifies production buffer switches without blanking the visible frame, cancellation of obsolete frames, partial replacement and explicit display disable/context loss." },
      { name: "Production desktop GPU capacity", status: "verified", evidence: "E6-T11d74d2 independently verifies 512 live/retained resources, 32 contexts and 64 renderer subcontexts through original MMIO, physical rendering and fresh checkpoint reconstruction. E5.5-T05c verifies 512 production storage tokens with unchanged byte ceilings. Native 2D color checkpoint reads are covered by E5.5-T05c1." },
      { name: "Paired GPU warm checkpoints", status: "verified", evidence: "E6-T11d74a/b/c independently verify native checkpoints and fresh worker reconstruction. E6-T11d74d independently verifies the published Omarchy ready artifact, initial/repeat GPU boots, new guest draws, trusted input and all software fast boots." },
      { name: "Native desktop applications", status: "in-progress", evidence: "E5.5-T05b verifies the signed RISC-V image. E5.5-T05c independently verifies Chromium, LibreOffice and Node/npm, including Writer save/reopen, desktop input and wallpaper restoration. E5.5-T05c1 verifies the color checkpoint budget; E5.5-T05d tracks paired application-image warm factories, restored launches and all-image persistence. Thirteen upstream application ports remain open." },
      { name: "Guest GPU offload", status: "partial", evidence: "E6-T11d independently verifies production WebGL2 qualification, typed VirGL capabilities, real Mesa/Hyprland worker rendering and retained scanout, including dimensional depth, transform feedback and native multisample resolve. Context-loss recovery verification remains E6-T11e. The launcher offers qualified GPU warm boots, explicit GPU cold boots and the existing software warm snapshot." },
      { name: "Multi-hart core state + SBI HSM", status: "pending" },
      { name: "SMP kernel boot (round-robin)", status: "pending" },
      { name: "RVWMO / wasm memory-model audit", status: "pending" },
    ],
  },
  {
    epic: "E7",
    title: "Babel",
    status: "pending",
    blurb: "Multi-arch rootfs + binfmt — run foreign-architecture binaries under emulation.",
    caps: [
      { name: "Multi-arch rootfs", status: "pending" },
      { name: "binfmt integration", status: "pending" },
    ],
  },
  {
    epic: "E8",
    title: "Chrome in Chrome",
    status: "cancelled",
    blurb: "Cancelled 2026-07-06 — superseded by E3.5 OCI Workloads. The record/replay ideas may return as their own epic.",
    caps: [],
  },
  {
    epic: "E9",
    title: "Session Time Travel",
    status: "verified",
    blurb: "Verified bounded Linux/GPU time travel: saved recordings, exact seeks and steps, private branches and local recording files. Full Omarchy cold qualification and performance budgets remain deferred and unproven.",
    caps: [
      { name: "Durable multi-session history store", status: "verified", evidence: "E9-T03: bounded IndexedDB chunks, atomic commit cursors, reload/crash and two-tab writer proofs" },
      { name: "Immutable historical disk roots", status: "verified", evidence: "E9-T04: private COW restores, exact base/generation bindings and shared-block retention" },
      { name: "Coherent software machine checkpoints", status: "verified", evidence: "E9-T05: exact native/input/disk tuple, atomic publication and private reload restore" },
      { name: "Local saved-session library", status: "verified", evidence: "E9-T06: real checkpoint controls, durable names and exact paused reopen" },
      { name: "Storage limits and shared-data deletion", status: "verified", evidence: "E9-T07: quota prefix, shared restore, crash recovery and independent verification" },
      { name: "Retention and reload milestone", status: "verified", evidence: "E9-T08: independently verified two-guest reload, file/RAM/input, quota, and deletion proof" },
      { name: "Exact event clock and bounded execution", status: "verified", probe: "event-clock", evidence: "E9-T09: independently verified exact stops, ordered effects, WFI/timers and restore on interpreter/JIT" },
      { name: "Delivered user input recording", status: "verified", probe: "input-recording", evidence: "E9-T10: guest input adapters, durable prefixes and replay ingress firewall" },
      { name: "Guest time and entropy recording", status: "verified", probe: "time-entropy", evidence: "E9-T11: independently verified RTC/entropy replay, stable JIT polling and zero live providers" },
      { name: "Offline network recording", status: "verified", probe: "network-capture", evidence: "E9-T13: real guest Ethernet intents, owned replies, exact delivery positions and zero live replay transport" },
      { name: "Owned device completion recording", status: "verified", probe: "device-completions", evidence: "E9-T12/T22t: authenticated base payloads, bounded large guest block DMA, real agent/audio DMA and revocable callback leases" },
      { name: "Saved full Linux replay", status: "verified", probe: "session-replay", evidence: "E9-T14: pinned Alpine session, durable event tape, interpreter/JIT state digests, first-divergence and unbranched-input checks" },
      { name: "Bounded native replay handoff", status: "verified", probe: "streamed-replay", evidence: "E9-T22g: Daybreak verified one private machine across bounded exact replay windows; full GPU workload qualification remains separate" },
      { name: "Incremental RAM keyframes", status: "verified", probe: "session-keyframe", evidence: "E9-T15: independently verified bounded dirty-page deltas, exact private restore, ancestor refusal and shared retention" },
      { name: "Seeking and reverse-step", status: "verified", probe: "session-seek", evidence: "E9-T16: independently verified transition fences, keyframe lookup and latest-request ownership" },
      { name: "Accelerated desktop keyframes", status: "verified", evidence: "E9-T17: independently verified Omarchy points, exact scanout restore, fresh owners, trusted input and library reopen" },
      { name: "Native owned GPU results", status: "verified", evidence: "E9-T18a–c: independently verified exact 32 MiB DMA and owned result/fence admission through the production browser bridge" },
      { name: "Pending GPU result keyframes", status: "verified", evidence: "E9-T18b–c: independently verified pending-work restore, recorded results and fresh callback leases in native and physical GPU replay" },
      { name: "Guest-visible GPU replay", status: "verified", evidence: "E9-T18c: independently verified durable RV64 GPU results, private seek and physical canvas in 1 GiB pure ICount/64; full Omarchy and performance qualification are deferred; bounded integration is tracked by T24" },
      { name: "Accessible session timeline", status: "verified", evidence: "E9-T19: independently verified saved Linux restoration, real console output, accessible controls and cancellation ownership" },
      { name: "Branches from saved history", status: "verified", evidence: "E9-T20: Daybreak verified isolated software/GPU continuations, real Linux files, private COW/input state, retained local assets and permanent offline network policy" },
      { name: "Paged state witness storage", status: "verified", probe: "witness-pages", evidence: "E9-T22i: Daybreak verified bounded durable state witnesses, complete cleanup and storage-only archive transfer; playback remains gated" },
      { name: "Large local session metadata", status: "verified", evidence: "E9-T22l: Daybreak verified exact saved-checkpoint continuation above the portable 4 GiB cap, bounded local admission, atomic rejection and unchanged portable archive limits" },
      { name: "Large local saved-data retention", status: "verified", evidence: "E9-T22m: Daybreak verified 16 GiB local retention admission, exact quota refusal, orphan cleanup and process-restart reopen against the original Omarchy prefix; full desktop qualification is deferred and unproven" },
      { name: "Bounded GPU history reads", status: "verified", probe: "gpu-history-reader", evidence: "E9-T22f: Daybreak verified complete native receipt/body/witness authentication before bounded cursor delivery" },
      { name: "Bounded GPU browser replay", status: "verified", probe: "gpu-history-replay", evidence: "E9-T22h: Daybreak verified authenticated witnessed windows through the browser timeline; full Omarchy qualification is deferred and unproven" },
      { name: "Exact GPU QueueNotify checkpoints", status: "verified", evidence: "E9-T22q: Daybreak verified control and cursor wake-up latches, unnotified descriptor replay through the next witness, and a two-queue notification race; original-cold Omarchy qualification is deferred" },
      { name: "Long GPU journal recording", status: "verified", probe: "gpu-journal-stream", evidence: "E9-T22e: Daybreak verified bounded native input/block recording, saved-byte authentication and failure recovery. E9-T22j verified a full keyframe with an owned block read parked after completion; full Omarchy qualification is deferred" },
      { name: "Owned live HTTP with zero-egress replay", status: "verified", probe: "owned-http", evidence: "E9-T22b: Daybreak-verified fixed local Slirp HTTP provider; full Alpine OFF/ON bodies, exact closed-server replay and zero replay egress" },
      { name: "Live execution with recording disabled", status: "verified", probe: "unrecorded-control", evidence: "Capture-OFF fixed profiles verified with full Alpine file/input work and physical GPU fixtures (E9-T22a); full desktop and performance qualification are deferred" },
      { name: "Recording and replay recovery", status: "verified", evidence: "E9-T23: actual Daybreak verified codec mutations, durable crash cuts, quota/GC schedules and real Linux/physical GPU recovery" },
      { name: "Bounded time-travel integration", status: "verified", evidence: "E9-T24: actual Daybreak verified real Linux input/files/network, physical GPU witnesses, fresh-profile seek/step/transfer and the main public release; full Omarchy and numeric performance claims excluded" },
      { name: "Local recording bundles", status: "verified", evidence: "E9-T21: Daybreak verified bounded software/GPU archives, authenticated closure and fresh-profile replay; matching installed runtime required" },
    ],
  },
];

// ════════════════════════════════════════════════════════════════════════════
// Linear-style roadmap — the Roadmap tab. Reads ./tasks.json (generated from the
// /tasks folder by tools/gen-tasks-json.py, the single source of truth). The
// ROADMAP array above is retained because main.js imports it
// for the legacy live-suite capability panel (now hidden); this module owns the
// public marketing roadmap and never touches those elements.
// ════════════════════════════════════════════════════════════════════════════

const STATUS = {
  verified: { label: "verified", color: "var(--green)", cls: "st-verified" },
  implemented: { label: "implemented", color: "#7fa2c9", cls: "st-implemented" },
  "evidence-needed": { label: "evidence-needed", color: "#7fa2c9", cls: "st-implemented" },
  "in-progress": { label: "in progress", color: "var(--amber)", cls: "st-progress" },
  pending: { label: "pending", color: "#77726a", cls: "st-pending" },
  blocked: { label: "blocked", color: "var(--red)", cls: "st-blocked" },
  "verification-debt": { label: "verification debt", color: "#a98aa0", cls: "st-debt" },
  cancelled: { label: "cancelled", color: "#5f5a52", cls: "st-cancelled" },
  decomposed: { label: "decomposed", color: "#8c867c", cls: "st-decomposed" },
};

function statusMeta(s) {
  return STATUS[s] || STATUS.pending;
}

// A "decomposed" parent was split into sub-tickets (seam decomposition). It carries
// `status: cancelled` in the source frontmatter, but it's superseded, not abandoned —
// we render it as a parent group with its sub-tickets nested, never as "cancelled".
function isDecomposed(t) {
  return Array.isArray(t.decomposed_into) && t.decomposed_into.length > 0;
}
function effStatus(t) {
  return isDecomposed(t) ? "decomposed" : t.status;
}

function h(tag, cls, text) {
  const n = document.createElement(tag);
  if (cls) n.className = cls;
  if (text != null) n.textContent = text;
  return n;
}

const state = {
  data: null,
  epics: [],
  filters: { search: "", epic: "", status: "" },
  view: "timeline", // "kanban" | "timeline"
};

function epicTitle(key) {
  const e = state.epics.find((x) => x.key === key);
  return e ? e.title : key;
}

function groupByEpic(tasks) {
  const map = new Map();
  for (const t of tasks) {
    if (!map.has(t.epicKey)) map.set(t.epicKey, []);
    map.get(t.epicKey).push(t);
  }
  // Preserve the /tasks epic ordering.
  const ordered = [];
  for (const e of state.epics) {
    if (map.has(e.key)) ordered.push([e.key, map.get(e.key)]);
  }
  return ordered;
}

function matchesFilter(t) {
  const f = state.filters;
  if (f.epic && t.epicKey !== f.epic) return false;
  if (f.status && t.status !== f.status) return false;
  if (f.search) {
    const q = f.search.toLowerCase();
    if (!(`${t.id} ${t.title} ${t.goal} ${t.boundary || ""}`.toLowerCase().includes(q))) return false;
  }
  return true;
}

// Small stacked progress bar: verified vs everything-else, coloured by status.
function stackBar(tasks) {
  // Cancelled/decomposed tickets don't fill the bar (they don't gate completion),
  // so exclude them from both the segments and the denominator.
  const counted = tasks.filter((t) => t.status !== "cancelled");
  const total = counted.length || 1;
  const order = ["verified", "implemented", "evidence-needed", "in-progress", "verification-debt", "blocked", "pending"];
  const counts = {};
  for (const t of counted) counts[t.status] = (counts[t.status] || 0) + 1;
  const bar = h("div", "rm-stack");
  for (const s of order) {
    if (!counts[s]) continue;
    const seg = h("span", "rm-stack-seg");
    seg.style.width = (counts[s] / total) * 100 + "%";
    seg.style.background = statusMeta(s).color;
    seg.title = `${counts[s]} ${statusMeta(s).label}`;
    bar.append(seg);
  }
  return bar;
}

// Overall burndown: remaining (non-verified, non-cancelled) tasks as the epic
// timeline advances — hand-rolled SVG, no libs. It is a *derived* burndown from
// the epic sequence (we have no historical dated snapshots), labelled as such.
function overallBurndown(tasks) {
  const wrap = h("div", "rm-overall-card");
  const active = tasks.filter((t) => t.status !== "cancelled");
  const total = active.length;
  const verified = active.filter((t) => t.status === "verified").length;

  const head = h("div", "rm-overall-head");
  head.append(h("span", "rm-overall-title", "Overall progress"));
  head.append(h("span", "rm-overall-num", `${verified} / ${total} verified`));
  wrap.append(head);

  const pct = total ? Math.round((verified / total) * 100) : 0;
  const pbar = h("div", "rm-progress");
  const fill = h("span", "rm-progress-fill");
  fill.style.width = pct + "%";
  pbar.append(fill);
  wrap.append(pbar);
  wrap.append(h("div", "rm-overall-foot", `${pct}% verified`));
  return wrap;
}

function taskCard(t) {
  const meta = statusMeta(effStatus(t));
  const card = h("button", `rm-card ${meta.cls}`);
  card.type = "button";
  card.dataset.id = t.id;

  const top = h("div", "rm-card-top");
  top.append(h("span", "rm-card-id", t.id));
  if (t.capstone) top.append(h("span", "rm-capstone", "★ capstone"));
  const badge = h("span", `rm-badge ${meta.cls}`, meta.label);
  top.append(badge);
  card.append(top);

  card.append(h("div", "rm-card-title", t.title));

  const foot = h("div", "rm-card-foot");
  if (t.estimate) foot.append(h("span", "rm-chip", t.estimate));
  if (t.criteriaTotal) foot.append(h("span", "rm-chip", `AC ${t.criteriaDone}/${t.criteriaTotal}`));
  if (t.depends_on && t.depends_on.length) foot.append(h("span", "rm-chip", `${t.depends_on.length} dep${t.depends_on.length > 1 ? "s" : ""}`));
  card.append(foot);

  card.addEventListener("click", () => openDetail(t.id));
  return card;
}

// childId → parent task, for every decomposed parent (incl. nested). Rebuilt each
// render so filtering never desyncs it.
let PARENTS = new Map();
function rebuildParentIndex() {
  PARENTS = new Map();
  for (const t of state.data.tasks) {
    if (isDecomposed(t)) for (const cid of t.decomposed_into) PARENTS.set(cid, t);
  }
}

// Jira-style: sub-tickets keep their own status column but sit inside a subtle grey
// box headed by a parent-context band (the parent's id + title, clickable). Siblings
// that land in the same column share one box, so the band isn't repeated. This
// replaces the old "cancelled" card for decomposed parents — the parent lives only
// as the band above its children.
function subGroup(parent, children) {
  const wrap = h("div", "rm-sub");
  const ctx = h("button", "rm-sub-ctx");
  ctx.type = "button";
  ctx.append(h("span", "rm-sub-ctx-id", parent.id));
  ctx.append(h("span", "rm-sub-ctx-title", parent.title));
  ctx.addEventListener("click", (e) => { e.stopPropagation(); openDetail(parent.id); });
  wrap.append(ctx);
  for (const c of children) wrap.append(taskCard(c));
  return wrap;
}

// Lay out a column body: standalone cards render loose; decomposed sub-tickets are
// grouped by parent (first-occurrence order preserved) into one grey box each.
function appendColumnCards(body, cards) {
  const order = [];
  const groups = new Map();
  for (const t of cards) {
    const p = PARENTS.get(t.id);
    if (!p) { order.push({ solo: t }); continue; }
    if (!groups.has(p)) { groups.set(p, []); order.push({ parent: p }); }
    groups.get(p).push(t);
  }
  for (const item of order) {
    if (item.solo) body.append(taskCard(item.solo));
    else body.append(subGroup(item.parent, groups.get(item.parent)));
  }
}

// Jira-style Kanban columns. Each status maps to one column; columns render in
// this fixed left-to-right order, and only columns with at least one card in the
// current epic (after filtering) are shown.
const COLUMNS = [
  { key: "pending", label: "Backlog", statuses: ["pending"] },
  { key: "in-progress", label: "In progress", statuses: ["in-progress"] },
  { key: "review", label: "In review", statuses: ["implemented", "evidence-needed"] },
  { key: "debt", label: "Verification debt", statuses: ["verification-debt"] },
  { key: "blocked", label: "Blocked", statuses: ["blocked"] },
  { key: "verified", label: "Done", statuses: ["verified"] },
  { key: "cancelled", label: "Cancelled", statuses: ["cancelled"] },
];

// An epic is "done" (collapsed by default) when it has active tasks and every
// non-cancelled task is verified.
function epicIsDone(tasks) {
  const active = tasks.filter((t) => t.status !== "cancelled");
  return active.length > 0 && active.every((t) => t.status === "verified");
}

// Remember which epics the user has manually toggled so re-renders (filtering,
// searching) keep their expanded/collapsed state.
const collapseOverride = new Map();
// Which epics are collapsed in the Timeline view (independent of the Kanban lanes).
const timelineCollapse = new Set();

function kanbanBoard(tasks) {
  const board = h("div", "rm-board");
  for (const col of COLUMNS) {
    const cards = tasks.filter((t) => col.statuses.includes(t.status));
    if (!cards.length) continue;
    const column = h("div", `rm-col rm-col-${col.key}`);
    const chead = h("div", "rm-col-head");
    chead.append(h("span", "rm-col-label", col.label));
    chead.append(h("span", "rm-col-count", String(cards.length)));
    column.append(chead);
    const body = h("div", "rm-col-body");
    appendColumnCards(body, cards);
    column.append(body);
    board.append(column);
  }
  return board;
}

// ── Timeline / Gantt view ───────────────────────────────────────────────────
// Plots each ticket on a REAL calendar using the evidence chain: the bar spans the
// first→last date the AI worked on it (git commits naming/touching the ticket, plus
// dated verification-log entries), with a tick per active day. Data comes from
// tasks.json `activity` / `firstActivity` / `lastActivity`, generated by
// tools/gen-tasks-json.py. No historical guesswork — only recorded dates.
function parseDay(s) {
  const [y, m, d] = s.split("-").map(Number);
  return new Date(y, m - 1, d);
}
function fmtTick(dt) {
  return `${dt.getMonth() + 1}/${dt.getDate()}`;
}
const DAY_MS = 86400000;

function renderTimeline(root, visible) {
  const range = state.data.activityRange;
  // Show ALL tickets (except decomposed parents, which live as their children) — including ones
  // with no recorded activity. Activity-bearing rows sort by first date; no-activity rows sort
  // after, by id.
  // Exclude cancelled tickets (and decomposed parents, which are status:cancelled too). An epic
  // whose only tickets are cancelled then has zero rows, so groupByEpic drops it entirely.
  const worked = visible.filter((t) => t.status !== "cancelled" && !isDecomposed(t)).sort((a, b) => {
    if (a.firstActivity && b.firstActivity) return a.firstActivity.localeCompare(b.firstActivity) || a.id.localeCompare(b.id);
    if (a.firstActivity) return -1;
    if (b.firstActivity) return 1;
    return a.id.localeCompare(b.id);
  });
  if (!range || !worked.length) {
    root.append(h("div", "rm-empty", "No recorded activity to plot for the current filters."));
    return;
  }
  // Domain: one day of padding each side of the recorded span.
  const start = parseDay(range.start).getTime() - DAY_MS;
  const end = parseDay(range.end).getTime() + 2 * DAY_MS;
  const span = Math.max(end - start, DAY_MS);
  const frac = (ms) => Math.min(1, Math.max(0, (ms - start) / span));
  const pct = (ms) => (frac(ms) * 100).toFixed(3) + "%";

  const gantt = h("div", "rm-gantt");
  const inner = h("div", "rm-gantt-inner");

  // Axis: weekly ticks.
  const axis = h("div", "rm-gantt-axis");
  axis.append(h("div", "rm-axis-spacer"));
  const axisTrack = h("div", "rm-axis-track");
  const firstMon = parseDay(range.start);
  firstMon.setDate(firstMon.getDate() - ((firstMon.getDay() + 6) % 7)); // back to Monday
  const weekMs = [];
  for (let t = firstMon.getTime(); t <= end; t += 7 * DAY_MS) {
    if (t < start) continue;
    weekMs.push(t);
    const tick = h("div", "rm-axis-tick");
    tick.style.left = pct(t);
    const lbl = h("div", "rm-axis-lbl", fmtTick(new Date(t)));
    lbl.style.left = pct(t);
    axisTrack.append(tick, lbl);
  }
  axis.append(axisTrack);
  inner.append(axis);

  const body = h("div", "rm-gantt-body");

  // Gridlines + today marker overlay (behind the rows).
  const grid = h("div", "rm-gridlines");
  const gspan = end - start;
  for (const t of weekMs) {
    const gl = h("div", "rm-gridline");
    gl.style.left = ((t - start) / gspan * 100).toFixed(3) + "%";
    grid.append(gl);
  }
  const now = new Date();
  const todayMs = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  if (todayMs >= start && todayMs <= end) {
    const tl = h("div", "rm-today");
    tl.style.left = ((todayMs - start) / gspan * 100).toFixed(3) + "%";
    tl.append(h("div", "rm-today-lbl", "today"));
    grid.append(tl);
  }
  body.append(grid);

  // Rows grouped by epic (epic order preserved), each collapsible.
  const groups = groupByEpic(worked);
  for (const [key, tasks] of groups) {
    const collapsed = timelineCollapse.has(key);
    const eh = h("div", "rm-g-epic");
    const ehead = h("button", "rm-g-epic-head");
    ehead.type = "button";
    ehead.append(h("span", "rm-caret", collapsed ? "▶" : "▼"));
    ehead.append(h("span", "rm-g-epic-name", `E${key} · ${epicTitle(key)}`));
    ehead.append(h("span", "rm-g-epic-num", `${tasks.length}`));
    ehead.addEventListener("click", () => {
      if (collapsed) timelineCollapse.delete(key); else timelineCollapse.add(key);
      render();
    });
    eh.append(ehead);
    eh.append(h("div"));
    body.append(eh);
    if (collapsed) continue;

    for (const t of tasks) {
      const row = h("div", "rm-g-row");
      const label = h("button", "rm-g-label");
      label.type = "button";
      const dot = h("span", "rm-g-dot-s");
      dot.style.background = statusMeta(effStatus(t)).color;
      label.append(dot, h("span", "rm-g-id", t.id), h("span", "rm-g-title", t.title));
      label.addEventListener("click", () => openDetail(t.id));
      row.append(label);

      const track = h("div", "rm-g-track");
      if (t.firstActivity) {
        const f = parseDay(t.firstActivity).getTime();
        const l = parseDay(t.lastActivity).getTime();
        const bar = h("div", "rm-g-bar");
        bar.style.left = pct(f);
        bar.style.width = Math.max(frac(l) - frac(f), 0) * 100 + "%";
        bar.style.background = statusMeta(effStatus(t)).color;
        bar.title = `${t.id}: ${t.firstActivity} → ${t.lastActivity} · ${t.commitCount} commit${t.commitCount === 1 ? "" : "s"} over ${t.activity.length} day${t.activity.length === 1 ? "" : "s"}`;
        bar.addEventListener("click", () => openDetail(t.id));
        track.append(bar);
        // One tick per active day.
        for (const e of t.activity) {
          const tk = h("div", "rm-g-tick");
          tk.style.left = pct(parseDay(e.date).getTime());
          track.append(tk);
        }
      } else {
        // No recorded activity yet — show the row with a muted marker instead of a bar.
        const na = h("div", "rm-g-noact", "no recorded activity");
        na.title = `${t.id}: no git/verification activity recorded`;
        track.append(na);
      }
      row.append(track);
      body.append(row);
    }
  }
  inner.append(body);
  gantt.append(inner);
  root.append(gantt);

  const legend = h("div", "rm-gantt-legend");
  const withAct = worked.filter((t) => t.firstActivity).length;
  legend.append(h("span", null, `${worked.length} tickets · ${withAct} with recorded activity · ${range.start} → ${range.end}`));
  const dotSpan = h("span");
  const dotI = h("i"); dotI.style.background = "var(--green)";
  dotSpan.append(dotI, document.createTextNode("bar = first→last evidence date · tick = an active day"));
  legend.append(dotSpan);
  root.append(legend);
}

function render() {
  const lanes = document.getElementById("rm-lanes");
  if (!lanes || !state.data) return;
  rebuildParentIndex();
  lanes.replaceChildren();

  const visible = state.data.tasks.filter(matchesFilter);
  const groups = groupByEpic(visible);
  const filtering = !!(state.filters.search || state.filters.status || state.filters.epic);

  const countEl = document.getElementById("rm-count");
  if (countEl) {
    // Cancelled tickets are excluded from the overall count (they don't gate completion).
    const totalCounted = state.data.tasks.filter((t) => t.status !== "cancelled").length;
    const visibleCounted = visible.filter((t) => t.status !== "cancelled").length;
    countEl.textContent = `${visibleCounted} of ${totalCounted} tasks`;
  }

  if (state.view === "timeline") {
    renderTimeline(lanes, visible);
    return;
  }

  if (!groups.length) {
    lanes.append(h("div", "rm-empty", "No tasks match the current filters."));
    return;
  }

  for (const [key, tasks] of groups) {
    const done = epicIsDone(tasks);
    const allCancelled = tasks.length > 0 && tasks.every((t) => t.status === "cancelled");
    // Collapsed by default when the epic is done OR fully cancelled — unless the user
    // overrode it, or an active filter is narrowing results (then always expand so hits show).
    let collapsed = done || allCancelled;
    if (collapseOverride.has(key)) collapsed = collapseOverride.get(key);
    else if (filtering) collapsed = false;

    const lane = h("section", `rm-lane${collapsed ? " collapsed" : ""}${done ? " done" : ""}${allCancelled ? " cancelled" : ""}`);

    const head = h("button", "rm-lane-head");
    head.type = "button";
    head.setAttribute("aria-expanded", String(!collapsed));
    head.append(h("span", "rm-caret", collapsed ? "▶" : "▼"));
    head.append(h("span", "rm-epic-tag", `E${key}`));
    head.append(h("span", "rm-epic-name", epicTitle(key)));
    const verified = tasks.filter((t) => t.status === "verified").length;
    // Cancelled tickets don't count toward completion — an epic whose only
    // non-verified tickets are cancelled is done.
    const counted = tasks.filter((t) => t.status !== "cancelled").length;
    if (done) head.append(h("span", "rm-epic-done", "✓ done"));
    else if (allCancelled) head.append(h("span", "rm-epic-done", "✕ cancelled"));
    head.append(h("span", "rm-epic-count", allCancelled ? `${tasks.length} cancelled` : `${verified}/${counted} verified`));
    head.addEventListener("click", () => {
      collapseOverride.set(key, !lane.classList.contains("collapsed") ? true : false);
      render();
    });
    lane.append(head);
    lane.append(stackBar(tasks));

    // Decomposed parents never render as cards (they'd read as "cancelled") — they
    // appear only as the grey parent-context band above their sub-tickets, which
    // stay in their own real status columns.
    const boardTasks = tasks.filter((t) => !isDecomposed(t));

    if (!collapsed && boardTasks.length) lane.append(kanbanBoard(boardTasks));
    lanes.append(lane);
  }
}

// ── Ticket detail — evidence lives in the ticket ────────────────────────────
function openDetail(id) {
  const t = state.data.tasks.find((x) => x.id === id);
  const panel = document.getElementById("rm-detail");
  if (!t || !panel) return;
  const meta = statusMeta(effStatus(t));
  panel.replaceChildren();

  const bar = h("div", "rm-detail-bar");
  const close = h("button", "rm-detail-close", "✕ Close");
  close.type = "button";
  close.addEventListener("click", closeDetail);
  bar.append(h("span", "rm-detail-id", t.id), h("span", `rm-badge ${meta.cls}`, meta.label), close);
  panel.append(bar);

  const body = h("div", "rm-detail-body");
  body.append(h("h3", "rm-detail-title", t.title));

  const kv = h("div", "rm-detail-kv");
  const add = (k, v) => { kv.append(h("dt", null, k), h("dd", null, v)); };
  add("Epic", `E${t.epicKey} — ${epicTitle(t.epicKey)}`);
  add("Status", meta.label);
  if (t.estimate) add("Estimate", t.estimate);
  add("Depends on", t.depends_on && t.depends_on.length ? t.depends_on.join(", ") : "—");
  if (t.capstone) add("Capstone", "★ epic capstone");
  body.append(kv);

  if (isDecomposed(t)) {
    body.append(h("h4", "rm-detail-h", `Decomposed into ${t.decomposed_into.length} sub-tickets`));
    const ul = h("ul", "rm-ac");
    for (const cid of t.decomposed_into) {
      const child = state.data.tasks.find((x) => x.id === cid);
      const li = h("li", "rm-ac-item");
      const cm = child ? statusMeta(effStatus(child)) : null;
      li.append(h("span", "rm-ac-box", child && child.status === "verified" ? "✓" : "○"));
      const link = h("button", "rm-ac-text rm-sub-link", child ? `${cid} — ${child.title}` : `${cid} — (not found)`);
      link.type = "button";
      if (child) link.addEventListener("click", () => openDetail(cid));
      li.append(link);
      if (cm) li.append(h("span", `rm-badge ${cm.cls}`, cm.label));
      ul.append(li);
    }
    body.append(ul);
  }

  if (t.goal) {
    body.append(h("h4", "rm-detail-h", "Goal"));
    body.append(h("p", "rm-detail-text", t.goal));
  }

  if (t.boundary) {
    body.append(h("h4", "rm-detail-h", "Boundary"));
    body.append(h("pre", "rm-log rm-boundary", t.boundary));
  }

  if (t.acceptanceContract) {
    body.append(h("h4", "rm-detail-h", "Acceptance contract"));
    body.append(h("pre", "rm-log rm-acceptance-contract", t.acceptanceContract));
  }

  if (t.criteria && t.criteria.length) {
    body.append(h("h4", "rm-detail-h", `Acceptance criteria (${t.criteriaDone}/${t.criteriaTotal})`));
    const ul = h("ul", "rm-ac");
    for (const c of t.criteria) {
      const li = h("li", c.checked ? "rm-ac-item done" : "rm-ac-item");
      li.append(h("span", "rm-ac-box", c.checked ? "✓" : "○"));
      li.append(h("span", "rm-ac-text", c.text));
      ul.append(li);
    }
    body.append(ul);
  }

  if (t.verificationLog) {
    body.append(h("h4", "rm-detail-h", "Verification log — evidence"));
    body.append(h("pre", "rm-log", t.verificationLog));
  }

  if (t.adversarial) {
    body.append(h("h4", "rm-detail-h", "Adversarial verification"));
    body.append(h("pre", "rm-log", t.adversarial));
  }

  const src = h("div", "rm-detail-src");
  src.append(h("span", null, "source: "), h("code", null, t.file));
  body.append(src);

  panel.append(body);
  panel.hidden = false;
  panel.scrollTop = 0;
  close.focus();
}

function closeDetail() {
  const panel = document.getElementById("rm-detail");
  if (panel) panel.hidden = true;
}

function populateFilters() {
  const epicSel = document.getElementById("rm-epic");
  if (epicSel) {
    for (const e of state.epics) {
      const o = h("option", null, `E${e.key} — ${e.title}`);
      o.value = e.key;
      epicSel.append(o);
    }
  }
  const statusSel = document.getElementById("rm-status");
  if (statusSel) {
    const present = [...new Set(state.data.tasks.map((t) => t.status))];
    for (const s of Object.keys(STATUS)) {
      if (!present.includes(s)) continue;
      const o = h("option", null, statusMeta(s).label);
      o.value = s;
      statusSel.append(o);
    }
  }
}

function wireControls() {
  const search = document.getElementById("rm-search");
  const epicSel = document.getElementById("rm-epic");
  const statusSel = document.getElementById("rm-status");
  search?.addEventListener("input", () => { state.filters.search = search.value.trim(); render(); });
  epicSel?.addEventListener("change", () => { state.filters.epic = epicSel.value; render(); });
  statusSel?.addEventListener("change", () => { state.filters.status = statusSel.value; render(); });

  const boardBtn = document.getElementById("rm-view-board");
  const timelineBtn = document.getElementById("rm-view-timeline");
  const setView = (v) => {
    state.view = v;
    boardBtn?.classList.toggle("active", v === "kanban");
    boardBtn?.setAttribute("aria-selected", String(v === "kanban"));
    timelineBtn?.classList.toggle("active", v === "timeline");
    timelineBtn?.setAttribute("aria-selected", String(v === "timeline"));
    render();
  };
  boardBtn?.addEventListener("click", () => setView("kanban"));
  timelineBtn?.addEventListener("click", () => setView("timeline"));
  // Reflect the initial view on the segmented control so the highlighted segment always
  // matches what's actually rendered (default is the Gantt/timeline view). initRoadmap()
  // calls render() right after this, so we only sync the button state here — no extra render.
  boardBtn?.classList.toggle("active", state.view === "kanban");
  boardBtn?.setAttribute("aria-selected", String(state.view === "kanban"));
  timelineBtn?.classList.toggle("active", state.view === "timeline");
  timelineBtn?.setAttribute("aria-selected", String(state.view === "timeline"));
  document.addEventListener("keydown", (e) => {
    // A guest canvas owns its keyboard. Never steal a captured slash (or Escape)
    // for the host roadmap, including when explicit UI-test hooks reveal panels.
    if (e.defaultPrevented || document.documentElement.dataset.wvmDesktop) return;
    if (e.key === "Escape") closeDetail();
    if (e.key === "/" && document.activeElement !== search && !document.getElementById("rm-detail")?.hidden === false) {
      // focus search unless typing in a field
      if (!/^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement?.tagName || "")) {
        e.preventDefault();
        search?.focus();
      }
    }
  });
}

async function initRoadmap() {
  const lanes = document.getElementById("rm-lanes");
  if (!lanes) return; // not on this page build
  try {
    const res = await fetch("./tasks.json", { cache: "no-cache" });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    state.data = await res.json();
    state.epics = state.data.epics || [];
  } catch (err) {
    lanes.append(h("div", "rm-empty", `Could not load tasks.json (${err.message}). Run: make tasks-json`));
    return;
  }

  const headline = document.getElementById("rm-headline");
  if (headline && state.data.headline) {
    headline.textContent = `${state.data.headline.verified} / ${state.data.headline.total} tasks verified across ${state.epics.length} epics`;
  }
  const overall = document.getElementById("rm-overall");
  if (overall) overall.replaceChildren(overallBurndown(state.data.tasks));

  populateFilters();
  wireControls();
  render();
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", initRoadmap);
} else {
  initRoadmap();
}
