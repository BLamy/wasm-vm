//! wasm-vm-wasm: the thin `wasm-bindgen` boundary over `wasm-vm-core`.
//!
//! Rule of the house (architectural bet #2): this crate adapts types and marshals calls —
//! `Vec<u8>` ↔ `Uint8Array`, `u64` registers ↔ `BigUint64Array`, `Result` → thrown
//! `JsError`. Emulator logic that sneaks in here can't be tested natively and doesn't
//! survive review.
//!
//! Re-entrancy is real and handled: a JS console callback that calls back into the machine
//! (`step`/`run`) would alias the borrow. The whole machine lives behind one `RefCell`, and
//! every entry point takes `&self` + `try_borrow_mut`, so a re-entrant call throws a
//! catchable `JsError` — never a wasm `unreachable` abort.

#[cfg(all(
    target_arch = "wasm32",
    feature = "virgl-control-proof",
    not(feature = "zicsr-stub")
))]
mod virgl_control_proof;

#[cfg(all(
    target_arch = "wasm32",
    feature = "virgl-renderer",
    not(feature = "zicsr-stub")
))]
mod session_gpu;
#[cfg(all(
    target_arch = "wasm32",
    any(feature = "virgl-renderer", feature = "virgl-control-proof"),
    not(feature = "zicsr-stub")
))]
mod virgl_host;
#[cfg(all(
    target_arch = "wasm32",
    feature = "virgl-renderer",
    not(feature = "zicsr-stub")
))]
mod virgl_linux;
#[cfg(all(
    target_arch = "wasm32",
    any(feature = "virgl-renderer", feature = "virgl-control-proof"),
    not(feature = "zicsr-stub")
))]
mod virgl_session_transport;

#[cfg(any(test, all(target_arch = "wasm32", not(feature = "zicsr-stub"))))]
mod snapshot_staging;
pub mod software_checkpoint;

use core::cell::RefCell;
use core::fmt::Write as _;
use core::sync::atomic::{AtomicBool, Ordering};

use wasm_bindgen::prelude::*;
// E4-T29 Phase 2: the in-wasm (browser) compiled-block executor.
mod event_clock;
mod jit_browser;
// E4-T40c4: the turbo loop's compiled tier in the browser.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
mod page_units;
mod session_devices;
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
mod session_http;
#[cfg(any(test, all(target_arch = "wasm32", not(feature = "zicsr-stub"))))]
mod session_input;
mod session_network;
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
mod session_replay;
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
mod session_sources;
pub use jit_browser::{BROWSER_MAX_BATCHES, BrowserExecutor};
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
pub use session_sources::SessionSourceProbe;
use wasm_vm_core::bus::mmap::{UART0_BASE, UART0_LEN};
use wasm_vm_core::dev::console::{ConsoleSink, Uart0Stub};
use wasm_vm_core::jit::CompiledBlockExecutor;
use wasm_vm_core::trace::{TraceRecord, TraceSink, fmt_canonical};
use wasm_vm_core::{Machine, RunOutcome};
// E3-T12d: the resume-snapshot format + coherence/restore-decision types (browser persistence glue).
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
use sha2::{Digest, Sha256};
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
use wasm_vm_core::resume;

// E3-net: browser-only (the boot site that consumes these is wasm+non-zicsr-gated), so gate the whole
// toggle to the same cfg — otherwise the const/fn are dead code on the native `-D warnings` clippy job.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
mod slirp_net {
    use core::cell::RefCell;
    use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use wasm_bindgen::JsCast;
    use wasm_bindgen::prelude::*;

    /// Gateway MAC for the browser slirp local stack (distinct from the guest's virtio-net MAC
    /// 52:54:00:12:34:56). The guest learns it via ARP for the gateway 10.0.2.2.
    pub(crate) const SLIRP_GATEWAY_MAC: [u8; 6] = [0x52, 0x54, 0x00, 0x12, 0x34, 0x02];

    /// When set, boots wire virtio-net to the slirp LOCAL stack (DHCP/ARP/ICMP) instead of loopback.
    /// Single-threaded browser → a plain atomic suffices. Set via `setSlirpNet` BEFORE booting.
    static SLIRP_NET: AtomicBool = AtomicBool::new(false);
    static SLIRP_LEASE_SECS: AtomicU32 = AtomicU32::new(wasm_vm_slirp::dhcp::DEFAULT_LEASE_SECS);
    static SLIRP_MTU: AtomicU32 = AtomicU32::new(wasm_vm_slirp::dhcp::DEFAULT_MTU as u32);
    std::thread_local! {
        static SLIRP_RELAY_URL: RefCell<Option<String>> = const { RefCell::new(None) };
        static SLIRP_RELAY_TOKEN: RefCell<Option<String>> = const { RefCell::new(None) };
        static SLIRP_TAILSCALE_WORKER: RefCell<Option<(String, JsValue)>> = const { RefCell::new(None) };
        static SLIRP_TAILSCALE_CONTROL: RefCell<Option<JsValue>> = const { RefCell::new(None) };
        static SLIRP_DOH_ENDPOINT: RefCell<Option<String>> = const { RefCell::new(None) };
        static SLIRP_DHCP_STATS: RefCell<Option<wasm_vm_slirp::DhcpStatsHandle>> = const { RefCell::new(None) };
    }

    pub(crate) fn slirp_net_enabled() -> bool {
        SLIRP_NET.load(Ordering::Relaxed)
    }

    pub(crate) fn slirp_relay_url() -> Option<String> {
        SLIRP_RELAY_URL.with(|url| url.borrow().clone())
    }

    pub(crate) fn take_slirp_relay_token() -> Vec<u8> {
        SLIRP_RELAY_TOKEN.with(|token| token.borrow_mut().take().unwrap_or_default().into_bytes())
    }

    pub(crate) fn take_slirp_tailscale_worker() -> Option<(String, JsValue)> {
        SLIRP_TAILSCALE_WORKER.with(|slot| slot.borrow_mut().take())
    }

    pub(crate) fn set_slirp_tailscale_control(worker: Option<JsValue>) {
        SLIRP_TAILSCALE_CONTROL.with(|slot| *slot.borrow_mut() = worker);
    }

    pub(crate) fn slirp_doh_endpoint() -> String {
        SLIRP_DOH_ENDPOINT.with(|endpoint| {
            endpoint
                .borrow()
                .clone()
                .unwrap_or_else(|| crate::doh_fetch::DEFAULT_DOH_ENDPOINT.to_owned())
        })
    }

    pub(crate) fn slirp_lease_secs() -> u32 {
        SLIRP_LEASE_SECS.load(Ordering::Relaxed).max(1)
    }

    pub(crate) fn slirp_mtu() -> u16 {
        SLIRP_MTU.load(Ordering::Relaxed).clamp(576, 1500) as u16
    }

    pub(crate) fn set_slirp_dhcp_stats(stats: wasm_vm_slirp::DhcpStatsHandle) {
        SLIRP_DHCP_STATS.with(|slot| *slot.borrow_mut() = Some(stats));
    }

    /// Choose the slirp local network stack (vs the default loopback) for subsequent boots.
    #[wasm_bindgen(js_name = setSlirpNet)]
    pub fn set_slirp_net(on: bool) {
        SLIRP_NET.store(on, Ordering::Relaxed);
        SLIRP_DHCP_STATS.with(|slot| *slot.borrow_mut() = None);
    }

    /// Configure the WebSocket relay used for outbound TCP on subsequent slirp boots. An empty URL
    /// keeps the local-only DHCP/ARP/ICMP stack.
    #[wasm_bindgen(js_name = setSlirpRelay)]
    pub fn set_slirp_relay(url: String) {
        SLIRP_RELAY_URL.with(|slot| {
            *slot.borrow_mut() = if url.trim().is_empty() {
                None
            } else {
                Some(url)
            };
        });
    }

    /// Stage a short-lived relay credential for exactly the next boot. It is kept out of URLs and
    /// consumed when the connector is constructed, so a later boot cannot silently replay it.
    #[wasm_bindgen(js_name = setSlirpRelayToken)]
    pub fn set_slirp_relay_token(token: String) {
        SLIRP_RELAY_TOKEN.with(|slot| {
            *slot.borrow_mut() = if token.is_empty() { None } else { Some(token) };
        });
    }

    /// Configure the dedicated Tailscale provider Worker for the next slirp boot. The structured
    /// config is consumed when the Worker starts; credentials are never placed in the Worker URL.
    /// Empty `url` selects no Tailscale provider and drops any previously staged config.
    #[wasm_bindgen(js_name = setSlirpTailscaleWorker)]
    pub fn set_slirp_tailscale_worker(url: String, config: JsValue) {
        SLIRP_TAILSCALE_WORKER.with(|slot| {
            *slot.borrow_mut() = if url.trim().is_empty() {
                None
            } else {
                Some((url, config))
            };
        });
    }

    /// Send a credential-free lifecycle command to the active provider Worker. Returns false when
    /// no Tailscale provider owns this boot (relay/offline selection never creates a Worker).
    #[wasm_bindgen(js_name = slirpTailscaleCommand)]
    pub fn slirp_tailscale_command(command: String) -> bool {
        if !matches!(command.as_str(), "login" | "logout" | "dispose") {
            return false;
        }
        SLIRP_TAILSCALE_CONTROL.with(|slot| {
            let Some(worker) = slot.borrow().as_ref().cloned() else {
                return false;
            };
            let Ok(post) = js_sys::Reflect::get(&worker, &JsValue::from_str("postMessage")) else {
                return false;
            };
            let Some(post) = post.dyn_ref::<js_sys::Function>() else {
                return false;
            };
            let message = js_sys::Object::new();
            if js_sys::Reflect::set(
                &message,
                &JsValue::from_str("type"),
                &JsValue::from_str(&command),
            )
            .is_err()
            {
                return false;
            }
            post.call1(&worker, &message).is_ok()
        })
    }

    /// Configure the RFC 8484 wire-format DoH endpoint. Empty restores the production default.
    #[wasm_bindgen(js_name = setSlirpDohEndpoint)]
    pub fn set_slirp_doh_endpoint(endpoint: String) {
        SLIRP_DOH_ENDPOINT.with(|slot| {
            *slot.borrow_mut() = if endpoint.trim().is_empty() {
                None
            } else {
                Some(endpoint)
            };
        });
    }

    /// Configure the DHCP lease duration for subsequent boots (used by the renewal acceptance).
    #[wasm_bindgen(js_name = setSlirpDhcpLeaseSeconds)]
    pub fn set_slirp_dhcp_lease_seconds(seconds: u32) {
        SLIRP_LEASE_SECS.store(seconds.max(1), Ordering::Relaxed);
    }

    /// Configure the DHCP-advertised link MTU for subsequent boots.
    #[wasm_bindgen(js_name = setSlirpMtu)]
    pub fn set_slirp_mtu(mtu: u32) {
        SLIRP_MTU.store(mtu.clamp(576, 1500), Ordering::Relaxed);
    }

    /// Snapshot the current boot's production DHCP exchanges for evidence and diagnostics.
    #[wasm_bindgen(js_name = slirpDhcpStats)]
    pub fn slirp_dhcp_stats() -> String {
        SLIRP_DHCP_STATS.with(|slot| {
            let Some(handle) = slot.borrow().as_ref().cloned() else {
                return "null".to_owned();
            };
            let stats = handle.snapshot();
            format!(
                "{{\"discovers\":{},\"offers\":{},\"requests\":{},\"acks\":{},\"renewRequests\":{},\"renewAcks\":{},\"naks\":{}}}",
                stats.discovers,
                stats.offers,
                stats.requests,
                stats.acks,
                stats.renew_requests,
                stats.renew_acks,
                stats.naks,
            )
        })
    }
}
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
use slirp_net::{
    SLIRP_GATEWAY_MAC, set_slirp_dhcp_stats, slirp_doh_endpoint, slirp_lease_secs, slirp_mtu,
    slirp_net_enabled, slirp_relay_url, take_slirp_relay_token, take_slirp_tailscale_worker,
};

// E3-T02 lazy-fetch backend. Compiled where it is actually used: the normal wasm build (behind
// `newChunkedDisk`) and native unit tests. Excluded from the zicsr-stub wasm build and the native
// lib build so it is never dead code under `-D warnings`.
#[cfg(any(all(target_arch = "wasm32", not(feature = "zicsr-stub")), test))]
mod chunked;
#[cfg(all(test, not(feature = "zicsr-stub")))]
mod critic_flush_reset;
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
mod session_checkpoint;
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
mod session_disk;
// E3-T10 storage-error classification — pure string logic, native-tested.
#[cfg(any(all(target_arch = "wasm32", not(feature = "zicsr-stub")), test))]
mod storage_err;
// The web-sys `fetch` glue is browser-only.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
mod http_fetch;
// E3-T15: browser DoH fetch transport + bounded poll-driven DNS worker.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
mod doh_fetch;
// The web-sys IndexedDB durable-overlay store is browser-only.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
mod idb_store;
// E3-T12d: the web-sys IndexedDB durable resume-snapshot store (chunked blob) is browser-only.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
mod snapshot_store;
// E3-net: JS WebSocket callbacks ↔ synchronous ws-proxy connector queues.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
mod ws_transport;
#[cfg(any(all(target_arch = "wasm32", not(feature = "zicsr-stub")), test))]
mod ws_transport_state;
// virtio-rng entropy source backed by the browser CSPRNG (`crypto.getRandomValues`).
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
mod crypto_entropy;
// E3-T21c: browser producer/consumer queues over the VM-private WVFT agent sockets.
#[cfg(any(test, all(target_arch = "wasm32", not(feature = "zicsr-stub"))))]
mod browser_file_transfer;
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
mod tailscale_dns;
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
mod worker_transport;

/// Incremental SHA-256 for browser `File.stream()` inputs. The UI hashes in bounded chunks before
/// offering a WVFT upload, avoiding `File.arrayBuffer()` and its whole-file heap spike.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
#[wasm_bindgen]
pub struct FileSha256(Option<browser_file_transfer::IncrementalSha256>);

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
impl Default for FileSha256 {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
#[wasm_bindgen]
impl FileSha256 {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self(Some(browser_file_transfer::IncrementalSha256::new()))
    }

    pub fn update(&mut self, bytes: &[u8]) -> Result<(), JsError> {
        self.0
            .as_mut()
            .ok_or_else(|| JsError::new("SHA-256 already finished"))?
            .update(bytes);
        Ok(())
    }

    pub fn finish(&mut self) -> Result<String, JsError> {
        self.0
            .take()
            .map(browser_file_transfer::IncrementalSha256::finish)
            .ok_or_else(|| JsError::new("SHA-256 already finished"))
    }
}

/// One-time browser diagnostics setup: route `log` to the JS console and install the
/// panic hook that turns Rust panics into readable console errors. Idempotent.
fn init_diagnostics() {
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Ordering::SeqCst) {
        return;
    }
    console_error_panic_hook::set_once();
    let _ = console_log::init_with_level(log::Level::Debug);
}

#[wasm_bindgen(js_name = initLogging)]
pub fn init_logging() {
    init_diagnostics();
}

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
fn parse_overlay_seed_identity(identity: Option<String>) -> Result<Option<[u8; 32]>, JsError> {
    identity
        .map(|hex| {
            browser_file_transfer::parse_sha256(&hex).map_err(|_| {
                JsError::new("overlay seed identity must be exactly 64 hex characters")
            })
        })
        .transpose()
}

/// The core crate version, exposed to JS.
#[wasm_bindgen]
pub fn version() -> String {
    wasm_vm_core::version().into()
}

/// E3-T10: the IndexedDB database name that holds a given image's durable overlay — so the
/// "reset disk" flow can `indexedDB.deleteDatabase(name)` for THIS image only (a second image's
/// overlay, in a different DB, survives). Same derivation the durable store uses
/// (`overlay_store_name(base_hash)` for legacy boots, or the exact shipped RAM+delta pair's
/// independent seed namespace), so it always matches. Omitting `seed_identity` preserves the
/// legacy name.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
#[wasm_bindgen(js_name = overlayDbName)]
pub fn overlay_db_name(
    manifest_json: &str,
    seed_identity: Option<String>,
) -> Result<String, JsError> {
    let manifest = wasm_vm_storage::ImageManifest::from_json(manifest_json)
        .map_err(|e| JsError::new(&format!("bad image manifest: {e:?}")))?;
    let base_binding = manifest.base_hash();
    Ok(match parse_overlay_seed_identity(seed_identity)? {
        Some(identity) => wasm_vm_storage::overlay_seed_store_name(&base_binding, &identity),
        None => wasm_vm_storage::overlay_store_name(&base_binding),
    })
}

/// E4 Alpine restore-on-load: seed the IndexedDB copy-on-write overlay for this chunked image with the
/// shipped `WVOD1` overlay-delta (the ~1 MB set of post-boot-dirtied 4 KiB blocks) BEFORE constructing
/// the persistent machine, so a subsequent [`WasmLinux::new_chunked_disk_persistent`]'s `load_blocks()`
/// picks them up and the restored guest's cache-miss disk reads return the *post-boot* block content.
///
/// Coherence is bound, not bypassed:
/// * the delta's `base_binding`/`image_len` must match this manifest's `base_hash`/`image_len`
///   (`delta_base_mismatch` otherwise) — a delta for a different chunked base is rejected;
/// * a brand-new (no meta, no blocks) store is seeded, while an existing store is accepted only when
///   its valid meta and complete block-index/value set exactly equal the delta. Any changed, added, or
///   removed user block is left untouched and returns `false`, forcing the paired RAM snapshot to be
///   skipped and the normal cold boot to continue over that existing overlay.
///
/// Returns `true` iff the delta was freshly seeded or the existing overlay is byte-exact, `false` for
/// any other existing state. Returning `false` never writes to the store.
/// The paired RAM snapshot rides the same overlay generation (0 for a fresh store); the restore's
/// `restoreDecisionCode` guard enforces the core-hash + base + generation triple before `loadSnapshotBlob`.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
#[wasm_bindgen(js_name = seedOverlayDelta)]
pub async fn seed_overlay_delta(
    manifest_json: String,
    delta_bytes: Vec<u8>,
    seed_identity: Option<String>,
) -> Result<bool, JsError> {
    let manifest = wasm_vm_storage::ImageManifest::from_json(&manifest_json)
        .map_err(|e| JsError::new(&format!("bad image manifest: {e:?}")))?;
    let base_binding = manifest.base_hash();
    let delta = wasm_vm_storage::OverlayDelta::from_bytes(&delta_bytes)
        .map_err(|e| JsError::new(&format!("overlay delta parse: {e:?}")))?;
    if delta.base_binding != base_binding || delta.image_len != manifest.image_len {
        return Err(JsError::new("delta_base_mismatch"));
    }

    let seed_identity = parse_overlay_seed_identity(seed_identity)?;
    let idb = idb_store::IdbStore::open(&base_binding, seed_identity.as_ref())
        .await
        .map_err(|e| JsError::new(&format!("IndexedDB open: {e:?}")))?;
    let meta = idb
        .read_meta()
        .await
        .map_err(|e| JsError::new(&format!("IndexedDB read meta: {e:?}")))?;
    let stored_blocks = idb
        .load_blocks()
        .await
        .map_err(|e| JsError::new(&format!("IndexedDB load blocks: {e:?}")))?;
    match delta.seed_decision(&manifest, meta.as_deref(), &stored_blocks) {
        wasm_vm_storage::OverlaySeedDecision::ReuseExact => return Ok(true),
        wasm_vm_storage::OverlaySeedDecision::PreserveExisting => return Ok(false),
        wasm_vm_storage::OverlaySeedDecision::SeedFresh => {}
    }
    idb.write_meta(&wasm_vm_storage::OverlayMeta::new(&manifest).to_bytes())
        .await
        .map_err(|e| JsError::new(&format!("IndexedDB write meta: {e:?}")))?;
    // Persist the delta blocks in bounded batches so a single strict txn is never the whole delta.
    for batch in delta.blocks.chunks(64) {
        idb.persist(batch)
            .await
            .map_err(|e| JsError::new(&format!("IndexedDB seed persist: {e:?}")))?;
    }
    Ok(true)
}

/// The E0-T14 golden `loops.elf` (the pinned benchmark workload) and its retired count.
const BENCH_ELF: &[u8] = include_bytes!("../../../guest/prebuilt/loops.elf");
const BENCH_RETIRED_PER_RUN: u64 = 48;

/// Instructions-per-second baseline (E0-T24), node + browser side. Runs `loops.elf` on the
/// trace-off (`run`) path repeatedly until at least `target_instrs` instructions have
/// retired (`≥ 10^7` keeps JS↔wasm boundary chatter out of the measurement), and returns a
/// `{ retired, ms }` object timed with `Date.now()`. MIPS = `retired / ms / 1000`. Each run
/// retires exactly the golden count (a reload is a clean reset), so `retired` is exact.
#[wasm_bindgen]
pub fn bench(target_instrs: u32) -> Result<JsValue, JsError> {
    let mut machine =
        Machine::try_new(1024 * 1024).map_err(|_| JsError::new("cannot allocate bench RAM"))?;
    let target = target_instrs as u64;
    let start = js_sys::Date::now();
    let mut retired = 0u64;
    while retired < target {
        machine
            .load_elf(BENCH_ELF)
            .map_err(|e| JsError::new(&format!("bench load_elf: {e:?}")))?;
        // trace-off path; each run retires exactly the golden count (verified natively).
        let _ = machine.run(1000);
        retired += BENCH_RETIRED_PER_RUN;
    }
    let ms = js_sys::Date::now() - start;

    let obj = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&obj, &"retired".into(), &JsValue::from_f64(retired as f64));
    let _ = js_sys::Reflect::set(&obj, &"ms".into(), &JsValue::from_f64(ms));
    Ok(obj.into())
}

/// A console sink that forwards each byte to a JS callback stored in a shared slot. The
/// slot is `Rc`-shared with [`WasmMachine`] so `set_console` can swap the callback without
/// re-attaching the device. The callback is cloned out before invocation, so no borrow of
/// the slot is held across the call into JS.
struct JsConsole {
    slot: std::rc::Rc<RefCell<Option<js_sys::Function>>>,
}

impl ConsoleSink for JsConsole {
    fn put_byte(&mut self, b: u8) {
        let cb = self.slot.borrow().clone();
        if let Some(f) = cb {
            // Ignore JS-side throws: a misbehaving callback must not corrupt the run.
            let _ = f.call1(&JsValue::NULL, &JsValue::from(b));
        }
    }
}

/// An observing sink that appends one canonical line for every interpreted retirement.
struct RunSink<'a> {
    trace: &'a mut String,
}

impl TraceSink for RunSink<'_> {
    fn retire(&mut self, r: &TraceRecord) {
        let _ = writeln!(self.trace, "{}", fmt_canonical(r));
    }
}

/// Everything the machine owns, behind one `RefCell` (see the re-entrancy note above).
struct Inner {
    machine: Machine,
    console: std::rc::Rc<RefCell<Option<js_sys::Function>>>,
    loaded: bool,
    exited: bool,
    trace_on: bool,
    trace: String,
}

/// JS-facing handle over [`wasm_vm_core::Machine`].
#[wasm_bindgen]
pub struct WasmMachine {
    inner: RefCell<Inner>,
}

/// Maps a failed re-entrant borrow to a catchable JsError.
fn reentrant() -> JsError {
    JsError::new("re-entrant call into WasmMachine (a console callback cannot drive the machine)")
}

/// Shared JS shape for both bare-metal and Linux wrappers' proof that translated code actually ran.
const JIT_RESIDENCY_REPACK_OFF: &str = "repack-off";
const JIT_RESIDENCY_CAP_256: &str = "cap-256";
const JIT_RESIDENCY_CAP_1024: &str = "cap-1024";

fn jit_residency_cap(policy: &str) -> Result<usize, JsError> {
    match policy {
        JIT_RESIDENCY_REPACK_OFF => Ok(jit_browser::BROWSER_MAX_BATCHES),
        JIT_RESIDENCY_CAP_256 => Ok(256),
        JIT_RESIDENCY_CAP_1024 => Ok(1024),
        other => Err(JsError::new(&format!(
            "unknown JIT residency policy {other:?}; expected repack-off, cap-256, or cap-1024"
        ))),
    }
}

fn jit_residency_label(has_executor: bool, max_batches: usize) -> &'static str {
    if !has_executor {
        return "disabled";
    }
    match max_batches {
        jit_browser::BROWSER_MAX_BATCHES => JIT_RESIDENCY_REPACK_OFF,
        256 => JIT_RESIDENCY_CAP_256,
        1024 => JIT_RESIDENCY_CAP_1024,
        _ => "custom",
    }
}

/// Attach the production browser executor with one explicit residency policy. The policy is
/// validated before mutating the machine, then applied before the executor is published, so an
/// invalid benchmark URL cannot leave a half-configured JIT attached.
fn enable_browser_jit(
    machine: &mut Machine,
    threshold: u32,
    residency_policy: &str,
) -> Result<(), JsError> {
    let max_batches = jit_residency_cap(residency_policy)?;
    let mut executor = jit_browser::BrowserExecutor::new_inline(machine).map_err(JsError::new)?;
    let mut budget = executor.jit_cache_stats().budget;
    budget.max_batches = max_batches;
    executor.set_jit_budget(budget);
    machine.set_executor(Box::new(executor));
    machine.set_block_cache(true);
    machine.set_interrupt_batching(true);
    machine.set_hotness_threshold(threshold.max(1));
    machine.set_block_discovery(true);
    machine.set_jit(true);
    Ok(())
}

fn admission_translator_supported(row: &wasm_vm_core::dispatch::AdmissionWitness) -> bool {
    let block = wasm_vm_core::dispatch::DecodedBlock::new(
        row.request.phys_pc,
        row.ops.clone(),
        row.request.code_bytes.len() as u64,
    );
    jit_translate::is_translatable(&block)
}

fn select_cold_counter_recycling(machine: &mut Machine, enabled: bool) -> bool {
    machine.set_cold_counter_recycling(enabled);
    machine.cold_counter_recycling_stats().enabled
}

fn cold_counter_recycling_fields(
    stats: wasm_vm_core::dispatch::ColdCounterRecyclingStats,
) -> (bool, String, String, u32, usize) {
    (
        stats.enabled,
        stats.epochs.to_string(),
        stats.discarded_counters.to_string(),
        stats.threshold,
        stats.capacity,
    )
}

fn cold_counter_recycling_object(machine: &Machine) -> JsValue {
    let (enabled, epochs, discarded, threshold, capacity) =
        cold_counter_recycling_fields(machine.cold_counter_recycling_stats());
    let obj = js_sys::Object::new();
    for (key, value) in [
        ("enabled", JsValue::from(enabled)),
        ("epochs", JsValue::from(epochs)),
        ("discardedCounters", JsValue::from(discarded)),
        ("threshold", JsValue::from(threshold)),
        ("capacity", JsValue::from(capacity as f64)),
    ] {
        let _ = js_sys::Reflect::set(&obj, &key.into(), &value);
    }
    obj.into()
}

fn admission_probe_object(machine: &Machine) -> JsValue {
    let stats = machine.admission_probe_stats();
    // false = disabled. Ordinary jitStats must not allocate any probe JS payload.
    if !stats.enabled {
        return JsValue::FALSE;
    }
    let obj = js_sys::Object::new();
    let set = |o: &js_sys::Object, key: &str, value: JsValue| {
        let _ = js_sys::Reflect::set(o, &key.into(), &value);
    };
    set(&obj, "enabled", stats.enabled.into());
    set(
        &obj,
        "capacity",
        (wasm_vm_core::dispatch::MAX_ADMISSION_WITNESSES as u32).into(),
    );
    set(
        &obj,
        "selection",
        "first-seen-full-map-refusals-per-generation".into(),
    );
    set(
        &obj,
        "entryScope",
        "interpreted-discovery-entries-only".into(),
    );
    for (key, value) in [
        ("generation", stats.generation),
        ("generationResets", stats.generation_resets),
        ("observedEntries", stats.observed_entries),
        ("fullMapRefusals", stats.full_map_refusals),
        ("overflowRefusals", stats.overflow_refusals),
        ("invalidBlocks", stats.invalid_blocks),
    ] {
        set(&obj, key, value.to_string().into());
    }
    set(&obj, "countsLen", (stats.counts_len as u32).into());
    set(
        &obj,
        "countsCapacity",
        (stats.counts_capacity as u32).into(),
    );
    set(&obj, "threshold", stats.threshold.into());
    let records = js_sys::Array::new();
    for row in &stats.records {
        let record = js_sys::Object::new();
        set(
            &record,
            "physPc",
            format!("{:#x}", row.request.phys_pc).into(),
        );
        let mut bytes = String::with_capacity(row.request.code_bytes.len() * 2);
        for byte in &row.request.code_bytes {
            let _ = write!(bytes, "{byte:02x}");
        }
        set(&record, "codeBytes", bytes.into());
        let lengths: js_sys::Array = row
            .request
            .op_lens
            .iter()
            .map(|n| JsValue::from(*n))
            .collect();
        set(&record, "opLens", lengths.into());
        set(
            &record,
            "terminator",
            format!("{:?}", row.request.terminator).into(),
        );
        for (key, value) in [
            ("generation", row.request.generation),
            ("entries", row.entries),
            ("firstEntry", row.first_entry),
            ("lastEntry", row.last_entry),
        ] {
            set(&record, key, value.to_string().into());
        }
        set(
            &record,
            "firstCountsLen",
            (row.first_counts_len as u32).into(),
        );
        set(
            &record,
            "lastCountsLen",
            (row.last_counts_len as u32).into(),
        );
        let reasons = js_sys::Object::new();
        for (key, value) in [
            ("countsFull", row.reasons.counts_full),
            ("counting", row.reasons.counting),
            ("nominated", row.reasons.nominated),
            ("excluded", row.reasons.excluded),
            ("dedupQueued", row.reasons.dedup_queued),
            ("dedupExcluded", row.reasons.dedup_excluded),
            ("fifoOverflow", row.reasons.fifo_overflow),
        ] {
            set(&reasons, key, value.to_string().into());
        }
        set(&record, "reasons", reasons.into());
        set(&record, "discoveryQueued", row.discovery_queued.into());
        set(&record, "compileQueued", row.compile_queued.into());
        set(
            &record,
            "executorResidentAtReport",
            row.executor_resident_at_report
                .map(JsValue::from)
                .unwrap_or(JsValue::NULL),
        );
        set(
            &record,
            "residencyScope",
            "physical-pc-at-report-not-historical-install-or-byte-identity".into(),
        );
        let supported = admission_translator_supported(row);
        let excluded = row.request.terminator.is_excluded();
        set(&record, "translatorSupported", supported.into());
        set(&record, "policyExcluded", excluded.into());
        set(
            &record,
            "translationEligible",
            (supported && !excluded).into(),
        );
        records.push(&record);
    }
    set(&obj, "records", records.into());
    obj.into()
}

#[cfg(test)]
mod cold_counter_recycling_tests {
    use super::{cold_counter_recycling_fields, select_cold_counter_recycling};
    use wasm_vm_core::{Machine, dispatch::ColdCounterRecyclingStats};

    #[test]
    fn cold_counter_recycling_wrapper_selection_and_lossless_stats_fields() {
        // Native adapter test of the shared selection/serialization helpers used by
        // both wrappers; this does not pretend to execute JS or boot WasmLinux.
        let mut machine = Machine::new(4096);
        let before = machine.snapshot();
        let discovery = machine.discovery_stats();
        assert_eq!(
            cold_counter_recycling_fields(machine.cold_counter_recycling_stats()),
            (false, "0".into(), "0".into(), 64, 65536)
        );
        for enabled in [true, true, false] {
            assert_eq!(
                select_cold_counter_recycling(&mut machine, enabled),
                enabled
            );
            assert_eq!(
                cold_counter_recycling_fields(machine.cold_counter_recycling_stats()),
                (enabled, "0".into(), "0".into(), 64, 65536)
            );
            assert_eq!(machine.discovery_stats(), discovery);
            assert_eq!(machine.snapshot(), before);
            assert!(!machine.jit_active());
            assert!(!machine.admission_probe_stats().enabled);
        }
        assert_eq!(
            cold_counter_recycling_fields(ColdCounterRecyclingStats {
                enabled: true,
                epochs: u64::MAX,
                discarded_counters: (1 << 53) + 1,
                threshold: 512,
                capacity: 65536,
            }),
            (
                true,
                "18446744073709551615".into(),
                "9007199254740993".into(),
                512,
                65536
            )
        );
        machine.set_hotness_threshold(512);
        assert_eq!(
            cold_counter_recycling_fields(machine.cold_counter_recycling_stats()),
            (false, "0".into(), "0".into(), 512, 65536)
        );
        assert!(!machine.admission_probe_stats().enabled);
    }
}

#[cfg(test)]
mod admission_probe_tests {
    use super::admission_translator_supported;
    use wasm_vm_core::dispatch::{BlockDiscovery, MicroOp};

    #[test]
    fn admission_probe_real_translator_integer_fp_move_arithmetic_and_csr_contrasts() {
        let op = |raw| MicroOp {
            instr: wasm_vm_core::decode::decode(raw).unwrap(),
            raw,
            len: 4,
        };
        let integer = [op(0x0010_8093), op(0x0000_006f)];
        let fp_move = [op(0xf000_0053), op(0x0000_006f)]; // FMV.W.X, not a guessed FP bucket.
        let fp_arithmetic = [op(0x0020_80d3), op(0x0000_006f)]; // FADD.S uses the pure helper.
        let fp_subtract = [op(0x0820_80d3), op(0x0000_006f)]; // FSUB.S: generic FP helper.
        let csr = [op(0x3000_1073)]; // CSRRW mstatus: nominated, but no translatable prefix.
        let mut discovery = BlockDiscovery::with_bounds(4, 1);
        discovery.set_admission_probe(true);
        discovery.on_block_entry(0, &integer);
        for (phys, ops) in [
            (4096, &integer[..]),
            (8192, &fp_move[..]),
            (12288, &fp_arithmetic[..]),
            (16384, &fp_subtract[..]),
            (20480, &csr[..]),
        ] {
            for _ in 0..3 {
                discovery.on_block_entry(phys, ops);
            }
        }
        let records = discovery.admission_probe_stats().records;
        assert_eq!(records.len(), 5);
        assert!(admission_translator_supported(&records[0]));
        assert!(admission_translator_supported(&records[1]));
        assert!(!records[1].request.terminator.is_excluded());
        assert!(admission_translator_supported(&records[2]));
        assert!(!records[2].request.terminator.is_excluded());
        assert!(admission_translator_supported(&records[3]));
        assert!(!records[3].request.terminator.is_excluded());
        assert!(!admission_translator_supported(&records[4]));
        assert!(!records[4].request.terminator.is_excluded());
        assert!(records.iter().all(|row| row.reasons.counts_full == 3));
        assert_eq!(
            records[1].request.code_bytes[..4],
            0xf000_0053u32.to_le_bytes()
        );
    }
}

fn jit_stats_object(machine: &Machine) -> JsValue {
    let obj = js_sys::Object::new();
    let set = |k: &str, v: &JsValue| {
        let _ = js_sys::Reflect::set(&obj, &JsValue::from_str(k), v);
    };
    let guest_retired = machine.irq_stats().retired;
    let mut has_executor = false;
    let mut executed_blocks = 0u64;
    let mut retired_via_jit = 0u64;
    let mut direct_chain_entries = 0u64;
    match machine.executor() {
        Some(e) => {
            has_executor = true;
            executed_blocks = e.executed_blocks();
            retired_via_jit = e.retired_via_jit();
            direct_chain_entries = e.direct_chain_entries();
            set("hasExecutor", &JsValue::from_bool(true));
            set(
                "compiledBlocks",
                &JsValue::from_f64(e.compiled_count() as f64),
            );
            set("executedBlocks", &JsValue::from_f64(executed_blocks as f64));
            set("retiredViaJit", &JsValue::from_f64(retired_via_jit as f64));
            set(
                "directChainEntries",
                &JsValue::from_f64(direct_chain_entries as f64),
            );
            set(
                "directChainLinks",
                &JsValue::from_f64(e.direct_chain_links() as f64),
            );
            let dynamic = e.dynamic_link_stats();
            set(
                "dynamicLinkAttempts",
                &JsValue::from_f64(dynamic.attempts as f64),
            );
            set("dynamicLinkHits", &JsValue::from_f64(dynamic.hits as f64));
            set(
                "dynamicLinkRefusals",
                &JsValue::from_f64(dynamic.refusals as f64),
            );
            set(
                "dynamicLinkRetargets",
                &JsValue::from_f64(dynamic.retargets as f64),
            );
            set(
                "dynamicLinkLiveEntries",
                &JsValue::from_f64(dynamic.live_entries as f64),
            );
            set(
                "dynamicLinkInstalls",
                &JsValue::from_f64(dynamic.installs as f64),
            );
        }
        None => {
            set("hasExecutor", &JsValue::from_bool(false));
            set("compiledBlocks", &JsValue::from_f64(0.0));
            set("executedBlocks", &JsValue::from_f64(0.0));
            set("retiredViaJit", &JsValue::from_f64(0.0));
            set("directChainEntries", &JsValue::from_f64(0.0));
            set("directChainLinks", &JsValue::from_f64(0.0));
            set("dynamicLinkAttempts", &JsValue::from_f64(0.0));
            set("dynamicLinkHits", &JsValue::from_f64(0.0));
            set("dynamicLinkRefusals", &JsValue::from_f64(0.0));
            set("dynamicLinkRetargets", &JsValue::from_f64(0.0));
            set("dynamicLinkLiveEntries", &JsValue::from_f64(0.0));
            set("dynamicLinkInstalls", &JsValue::from_f64(0.0));
        }
    }
    let entry_cost = machine
        .executor()
        .map(|e| e.entry_cost_stats())
        .unwrap_or_default();
    let entry_cost_obj = js_sys::Object::new();
    let set_entry_cost = |k: &str, v: u64| {
        let _ = js_sys::Reflect::set(
            &entry_cost_obj,
            &JsValue::from_str(k),
            &JsValue::from_f64(v as f64),
        );
    };
    let _ = js_sys::Reflect::set(
        &entry_cost_obj,
        &JsValue::from_str("timingEnabled"),
        &JsValue::from_bool(entry_cost.timing_enabled),
    );
    set_entry_cost("timerReads", entry_cost.timer_reads);
    set_entry_cost("hostEntries", entry_cost.host_entries);
    set_entry_cost("stateCopyCalls", entry_cost.state_copy_calls);
    set_entry_cost("stateCopyBytes", entry_cost.state_copy_bytes);
    set_entry_cost("stateCopyNs", entry_cost.state_copy_ns);
    set_entry_cost("engineEntryNs", entry_cost.engine_entry_ns);
    set_entry_cost(
        "indirectTableDispatches",
        entry_cost.indirect_table_dispatches,
    );
    set_entry_cost("authorityChecks", entry_cost.authority_checks);
    set_entry_cost("memorySplitExits", entry_cost.memory_split_exits);
    set_entry_cost("deviceBoundaries", entry_cost.device_boundaries);
    set_entry_cost("deviceBoundaryNs", entry_cost.device_boundary_ns);
    set("entryCost", &entry_cost_obj.into());
    set(
        "jitRegionChaining",
        &JsValue::from_bool(machine.executor().is_some_and(|e| e.chaining())),
    );
    set(
        "jitDynamicChaining",
        &JsValue::from_bool(machine.executor().is_some_and(|e| e.dynamic_chaining())),
    );
    let logical_blocks_per_engine_call = if !has_executor || executed_blocks == 0 {
        0.0
    } else if direct_chain_entries == 0 {
        1.0
    } else {
        direct_chain_entries as f64 / executed_blocks as f64
    };
    let jit_retired_share = if guest_retired == 0 {
        0.0
    } else {
        retired_via_jit as f64 / guest_retired as f64
    };
    set("guestRetired", &JsValue::from_f64(guest_retired as f64));
    set("jitEngineCalls", &JsValue::from_f64(executed_blocks as f64));
    set(
        "jitLogicalBlocksPerEngineCall",
        &JsValue::from_f64(logical_blocks_per_engine_call),
    );
    set("jitRetiredShare", &JsValue::from_f64(jit_retired_share));
    // Keep the original proof counters above stable while exposing the cumulative mechanics that
    // explain a browser benchmark: how often the outer dispatch loop was re-entered, how many
    // links a compiled chain actually followed, whether the compiled cache is churning, and how
    // often the physical predecode cache was reused. These are diagnostics only; none participates
    // in execution or acceptance decisions.
    let chain = machine.chain_stats();
    set(
        "chainLinksMade",
        &JsValue::from_f64(chain.links_made as f64),
    );
    set("chainLinksCut", &JsValue::from_f64(chain.links_cut as f64));
    set(
        "chainDispatchEntries",
        &JsValue::from_f64(chain.dispatch_entries as f64),
    );
    set(
        "chainMaxDepth",
        &JsValue::from_f64(chain.max_chain_depth as f64),
    );
    set(
        "chainLinksFollowed",
        &JsValue::from_f64(chain.total_links_followed() as f64),
    );
    let cache = machine.jit_cache_stats();
    let pause = machine.jit_pause_stats();
    set(
        "jitResidencyPolicy",
        &JsValue::from_str(jit_residency_label(has_executor, cache.budget.max_batches)),
    );
    set(
        "jitResidencyCap",
        &JsValue::from_f64(if has_executor {
            cache.budget.max_batches as f64
        } else {
            0.0
        }),
    );
    set(
        "jitSubmittedMembers",
        &JsValue::from_f64(pause.total_submitted_blocks as f64),
    );
    set("jitCompilePauseNs", &JsValue::from_f64(pause.sum_ns as f64));
    set(
        "jitCompilePauseMaxNs",
        &JsValue::from_f64(pause.max_ns as f64),
    );
    set(
        "jitCompilePauseSamples",
        &JsValue::from_f64(pause.count as f64),
    );
    set(
        "jitCacheInstalls",
        &JsValue::from_f64(cache.installs as f64),
    );
    set(
        "jitCacheRetranslations",
        &JsValue::from_f64(cache.retranslations as f64),
    );
    set(
        "jitCacheEvictions",
        &JsValue::from_f64(cache.evictions as f64),
    );
    set("jitCacheBatches", &JsValue::from_f64(cache.batches as f64));
    set(
        "jitCacheCodeBytes",
        &JsValue::from_f64(cache.code_bytes as f64),
    );
    let (compile_queue, queue_depth, capacity) = machine.compile_queue_stats();
    let compile_queue_obj = js_sys::Object::new();
    for (key, value) in [
        ("admitted", compile_queue.admitted),
        ("droppedBackpressure", compile_queue.dropped_backpressure),
        ("cancelledStale", compile_queue.cancelled_stale),
        ("popped", compile_queue.popped),
        ("queueHighWater", compile_queue.hwm as u64),
        ("queueDepth", queue_depth as u64),
        ("capacity", capacity as u64),
    ] {
        let _ = js_sys::Reflect::set(
            &compile_queue_obj,
            &JsValue::from_str(key),
            &JsValue::from_f64(value as f64),
        );
    }
    set("compileQueue", &compile_queue_obj.into());
    let discovery = machine.discovery_stats();
    let discovery_obj = js_sys::Object::new();
    for (key, value) in [
        ("nominated", discovery.nominated),
        ("deduped", discovery.deduped),
        ("droppedStale", discovery.dropped_stale),
        ("droppedOverflow", discovery.dropped_overflow),
        ("countsDropped", discovery.counts_dropped),
        ("excluded", discovery.excluded),
        ("queueDepth", discovery.queue_depth as u64),
        ("queueHighWater", discovery.queue_hwm as u64),
        ("candidates", discovery.candidates as u64),
        ("generation", discovery.generation),
    ] {
        let _ = js_sys::Reflect::set(
            &discovery_obj,
            &JsValue::from_str(key),
            &JsValue::from_f64(value as f64),
        );
    }
    set("discovery", &discovery_obj.into());
    set(
        "decodedCacheEntries",
        &JsValue::from_f64(machine.decoded_cache_entries() as f64),
    );
    set(
        "decodedBlocksDiscarded",
        &JsValue::from_f64(discovery.blocks_discarded as f64),
    );
    set(
        "decodedCacheFlushes",
        &JsValue::from_f64(discovery.cache_flushes as f64),
    );
    set(
        "discoveryGeneration",
        &JsValue::from_f64(discovery.generation as f64),
    );
    let (entry_hits, builds) = machine.block_cache_entry_stats();
    set("blockEntryHits", &JsValue::from_f64(entry_hits as f64));
    set("blockBuilds", &JsValue::from_f64(builds as f64));
    set("admissionProbe", &admission_probe_object(machine));
    set(
        "coldCounterRecycling",
        &cold_counter_recycling_object(machine),
    );
    // The turbo run loop (interpreter-only execution): host-side counters, never machine state.
    // (Compiled out with the turbo loop under core's zicsr-stub.)
    #[cfg(not(feature = "zicsr-stub"))]
    {
        let turbo = machine.turbo_stats();
        let turbo_obj = js_sys::Object::new();
        let _ = js_sys::Reflect::set(
            &turbo_obj,
            &JsValue::from_str("enabled"),
            &JsValue::from_bool(machine.turbo()),
        );
        for (key, value) in [
            ("entries", turbo.entries),
            ("blocks", turbo.blocks),
            ("inlineOps", turbo.inline_ops),
            ("slowOps", turbo.slow_ops),
            ("exitHorizon", turbo.exit_horizon),
            ("exitBudget", turbo.exit_budget),
            ("exitBoundary", turbo.exit_boundary),
            ("exitTrap", turbo.exit_trap),
        ] {
            let _ = js_sys::Reflect::set(
                &turbo_obj,
                &JsValue::from_str(key),
                &JsValue::from_f64(value as f64),
            );
        }
        set("turbo", &turbo_obj.into());
    }
    obj.into()
}

#[wasm_bindgen]
impl WasmMachine {
    /// Explicit local admission trial selection; no implicit JIT/profiling/timer change.
    #[wasm_bindgen(js_name = setColdCounterRecycling)]
    pub fn set_cold_counter_recycling(&self, enabled: bool) -> Result<bool, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        Ok(select_cold_counter_recycling(&mut inner.machine, enabled))
    }

    /// Explicit boot diagnostic only; does not enable profiling or change JIT policy.
    #[wasm_bindgen(js_name = setAdmissionProbe)]
    pub fn set_admission_probe(&self, enabled: bool) -> Result<bool, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.machine.set_admission_probe(enabled);
        Ok(enabled)
    }

    /// Construct a machine with `ram_mib` MiB of zeroed guest RAM and a UART0 console
    /// wired to a (initially unset) JS callback. A `ram_mib` too large to allocate throws
    /// a catchable `JsError` — never a wasm `unreachable` abort that would poison the
    /// module (the allocation goes through `try_reserve_exact`).
    #[wasm_bindgen(constructor)]
    pub fn new(ram_mib: u32) -> Result<WasmMachine, JsError> {
        init_diagnostics();
        let bytes = (ram_mib as usize).saturating_mul(1024 * 1024);
        let mut machine = Machine::try_new(bytes)
            .map_err(|_| JsError::new(&format!("cannot allocate {ram_mib} MiB of guest RAM")))?;
        // E4-T40f: block discovery only feeds the JIT; `enableJit` turns it back on.
        machine.set_block_discovery(false);
        let console = std::rc::Rc::new(RefCell::new(None));
        // The console device is always attached: guests store to UART0 to print, and an
        // unmapped store would trap. Until set_console runs, bytes are simply dropped.
        machine
            .bus_mut()
            .attach(
                UART0_BASE,
                UART0_LEN,
                Box::new(Uart0Stub::new(JsConsole {
                    slot: console.clone(),
                })),
            )
            .expect("UART0 sits in a fixed, un-contended MMIO slot");
        Ok(WasmMachine {
            inner: RefCell::new(Inner {
                machine,
                console,
                loaded: false,
                exited: false,
                trace_on: false,
                trace: String::new(),
            }),
        })
    }

    /// Size of guest RAM in bytes.
    #[wasm_bindgen(js_name = ramLen)]
    pub fn ram_len(&self) -> Result<usize, JsError> {
        Ok(self
            .inner
            .try_borrow()
            .map_err(|_| reentrant())?
            .machine
            .ram_len())
    }

    /// Install (or replace) the per-byte console callback: `fn(byte: number)`.
    #[wasm_bindgen(js_name = setConsole)]
    pub fn set_console(&self, cb: js_sys::Function) -> Result<(), JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        *inner.console.borrow_mut() = Some(cb);
        Ok(())
    }

    /// Load a bare-metal rv64 ELF. A malformed image throws a `JsError` naming the
    /// `ElfError` variant and leaves the machine usable (RAM is validated before it is
    /// written).
    #[wasm_bindgen(js_name = loadElf)]
    pub fn load_elf(&self, bytes: &[u8]) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        if inner.machine.session_position().is_some() {
            return Err(JsError::new("cannot replace an active session's ELF"));
        }
        inner
            .machine
            .load_elf(bytes)
            .map_err(|e| JsError::new(&format!("load_elf failed: {e:?}")))?;
        inner.loaded = true;
        inner.exited = false;
        Ok(())
    }

    /// E4-T29 Phase 2: attach the in-wasm (browser) JIT executor to this machine and arm tier-up.
    /// Mirrors the native CLI `--jit` wiring (constructs the executor, calls `set_executor`, turns on
    /// the block cache + interrupt batching + hotness discovery) so a booted browser guest executes
    /// translated blocks. The interpreter stays the oracle: with the JIT off (this never called) the
    /// run loop is byte-identical to the pre-T29 path. `threshold` is the hotness count before a block
    /// is nominated for compilation (1 = eager, for tests). The caller is responsible for gating this
    /// on `crossOriginIsolated` (E4-T22 `selectJitBackend`) — see `web/cpu-isolation.js`.
    #[wasm_bindgen(js_name = enableJit)]
    pub fn enable_jit(&self, threshold: u32) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        enable_browser_jit(&mut inner.machine, threshold, JIT_RESIDENCY_REPACK_OFF)
    }

    /// E4-T38: attach the browser JIT with one explicit residency screen. `repack-off` is the
    /// current single-pass batcher with the conservative 24-module browser cap; `cap-256` and
    /// `cap-1024` retain the same translator and eviction policy while changing only the live-batch
    /// cap. Validate and apply the policy before publishing the executor so a bad benchmark label
    /// cannot leave a partially initialized machine.
    #[wasm_bindgen(js_name = enableJitWithPolicy)]
    pub fn enable_jit_with_policy(
        &self,
        threshold: u32,
        residency_policy: String,
    ) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        enable_browser_jit(&mut inner.machine, threshold, &residency_policy)
    }

    /// Arm or disarm the same profiler used by the Linux wrapper. Browser-JIT entry clocks follow
    /// this state, while their deterministic structural counters remain enabled in both modes.
    #[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
    #[wasm_bindgen(js_name = setProfiling)]
    pub fn set_profiling(&self, on: bool) -> Result<bool, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        Ok(set_machine_profiling(&mut inner.machine, on))
    }

    /// E4-T39: toggle static region chaining without rebuilding the generated modules.
    #[wasm_bindgen(js_name = setChaining)]
    pub fn set_chaining(&self, on: bool) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.machine.set_chaining(on);
        Ok(())
    }

    /// E4-T39: toggle generated dynamic-return (`jalr`) chaining independently of static regions.
    #[wasm_bindgen(js_name = setDynamicChaining)]
    pub fn set_dynamic_chaining(&self, on: bool) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.machine.set_dynamic_chaining(on);
        Ok(())
    }

    /// Enable or disable canonical instruction tracing (appended to an internal buffer;
    /// drain it with `takeTrace`).
    #[wasm_bindgen(js_name = setTrace)]
    pub fn set_trace(&self, on: bool) -> Result<(), JsError> {
        self.inner
            .try_borrow_mut()
            .map_err(|_| reentrant())?
            .trace_on = on;
        Ok(())
    }

    /// Take and clear the accumulated canonical trace.
    #[wasm_bindgen(js_name = takeTrace)]
    pub fn take_trace(&self) -> Result<String, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        Ok(core::mem::take(&mut inner.trace))
    }

    /// Run up to `max_instrs` instructions, returning a status object:
    /// `{ kind: "exited"|"trapped"|"max", code?, cause?, tval?, retired }`.
    pub fn run(&self, max_instrs: u32) -> Result<JsValue, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        Self::guard_runnable(&inner)?;
        let (outcome, retired) = Self::drive(&mut inner, max_instrs as u64);
        Self::status_object(&mut inner, outcome, retired)
    }

    /// Step up to `n` instructions, returning how many retired. Same engine as `run`
    /// (HTIF is consulted), but the caller reads a plain count instead of a status object.
    pub fn step(&self, n: u32) -> Result<u32, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        Self::guard_runnable(&inner)?;
        let (outcome, retired) = Self::drive(&mut inner, n as u64);
        if let RunOutcome::SessionStopped(error) = outcome {
            return Err(JsError::new(&format!("session_clock: {error:?}")));
        }
        if let RunOutcome::Exited(_) = outcome {
            inner.exited = true;
        }
        Ok(retired as u32)
    }

    /// The 33 architectural registers as a `BigUint64Array`: `[pc, x0, x1, …, x31]`.
    pub fn registers(&self) -> Result<js_sys::BigUint64Array, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        let snap = inner.machine.snapshot();
        let out = js_sys::BigUint64Array::new_with_length(33);
        out.set_index(0, snap.pc);
        for (i, v) in snap.xregs.iter().enumerate() {
            out.set_index(i as u32 + 1, *v);
        }
        Ok(out)
    }

    /// SHA-256 of guest RAM as 64 lowercase hex chars (matches the CLI `--dump-state`).
    #[wasm_bindgen(js_name = stateDigest)]
    pub fn state_digest(&self) -> Result<String, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        Ok(inner.machine.snapshot().hex_digest())
    }

    /// E2-T20: the interrupt/trap counters + storm/WFI diagnosis as a JS object
    /// `{ retired, wfi, exceptions:[16], interrupts:[16], claims:[32], storm:bool, wfiReport:string|null }`.
    /// E2-T26's UI surfaces these so a browser boot that death-spirals shows a diagnosis instead
    /// of a silently-pinned tab.
    #[wasm_bindgen(js_name = getStats)]
    pub fn get_stats(&self) -> Result<JsValue, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        let s = inner.machine.irq_stats();
        let obj = js_sys::Object::new();
        let set = |k: &str, v: &JsValue| {
            let _ = js_sys::Reflect::set(&obj, &JsValue::from_str(k), v);
        };
        let u64_arr = |a: &[u64]| {
            let arr = js_sys::Array::new();
            for &x in a {
                arr.push(&JsValue::from_f64(x as f64));
            }
            arr
        };
        set("retired", &JsValue::from_f64(s.retired as f64));
        set("wfi", &JsValue::from_f64(s.wfi as f64));
        set("exceptions", &u64_arr(&s.exc));
        set("interrupts", &u64_arr(&s.int));
        set("claims", &u64_arr(&s.claims));
        set("storm", &JsValue::from_bool(s.last_storm.is_some()));
        match &s.last_wfi_report {
            Some(r) => set("wfiReport", &JsValue::from_str(r)),
            None => set("wfiReport", &JsValue::NULL),
        }
        Ok(obj.into())
    }

    /// E4-T31: the bare-metal wrapper's authoritative compiled-tier counters. This mirrors the
    /// Linux wrapper and lets hosts distinguish a bounded JIT run from an interpreted trace run.
    #[wasm_bindgen(js_name = jitStats)]
    pub fn jit_stats(&self) -> Result<JsValue, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        Ok(jit_stats_object(&inner.machine))
    }
}

impl WasmMachine {
    fn guard_runnable(inner: &Inner) -> Result<(), JsError> {
        if !inner.loaded {
            return Err(JsError::new("run/step called before load_elf()"));
        }
        if inner.exited {
            return Err(JsError::new(
                "machine already exited; load a fresh ELF to continue",
            ));
        }
        Ok(())
    }

    /// Run the engine for `budget` work slots, splitting the `Inner` borrow so the trace buffer and
    /// machine are disjoint. Tracing forces one-record-per-retire interpretation; otherwise the
    /// zero-record path keeps an armed JIT active. The core retirement delta is authoritative for
    /// both modes (a sink cannot count the interior of a compiled block).
    fn drive(inner: &mut Inner, budget: u64) -> (RunOutcome, u64) {
        let Inner {
            machine,
            trace,
            trace_on,
            ..
        } = inner;
        let retired_before = machine.irq_stats().retired;
        let outcome = if *trace_on {
            let mut sink = RunSink { trace };
            machine.run_traced(budget, &mut sink)
        } else {
            machine.run(budget)
        };
        let retired = machine.irq_stats().retired.wrapping_sub(retired_before);
        (outcome, retired)
    }

    fn status_object(
        inner: &mut Inner,
        outcome: RunOutcome,
        retired: u64,
    ) -> Result<JsValue, JsError> {
        let obj = js_sys::Object::new();
        let set = |k: &str, v: &JsValue| {
            let _ = js_sys::Reflect::set(&obj, &JsValue::from_str(k), v);
        };
        set("retired", &JsValue::from_f64(retired as f64));
        match outcome {
            RunOutcome::SessionStopped(error) => {
                return Err(JsError::new(&format!("session_clock: {error:?}")));
            }
            RunOutcome::Exited(code) => {
                inner.exited = true;
                set("kind", &JsValue::from_str("exited"));
                set("code", &JsValue::from_f64(code as f64));
            }
            RunOutcome::Trapped(t) => {
                set("kind", &JsValue::from_str("trapped"));
                set("cause", &JsValue::from_str(&format!("{:?}", t.cause)));
                set("tval", &JsValue::from_f64(t.tval as f64));
            }
            RunOutcome::MaxInstrs => {
                set("kind", &JsValue::from_str("max"));
            }
            // E2-T17: syscon/SBI reset surfaced as an event kind for the JS host (E2-T21/T26
            // consume it — poweroff closes the tab/worker, reboot re-inits the machine).
            RunOutcome::Reset(r) => {
                inner.exited = matches!(
                    r,
                    wasm_vm_core::ExitReason::PowerOff | wasm_vm_core::ExitReason::Fail(_)
                );
                set("kind", &JsValue::from_str("reset"));
                let (reason, code) = match r {
                    wasm_vm_core::ExitReason::PowerOff => ("poweroff", 0u16),
                    wasm_vm_core::ExitReason::Reboot => ("reboot", 0),
                    wasm_vm_core::ExitReason::Fail(c) => ("fail", c),
                };
                set("reason", &JsValue::from_str(reason));
                set("code", &JsValue::from_f64(code as f64));
            }
        }
        Ok(obj.into())
    }
}

/// E2-T16: the browser wall clock for the goldfish RTC — `Date.now()` (ms since the Unix
/// epoch) scaled to nanoseconds. Kept here (not `crates/core`) because core bans host time
/// sources for determinism. This is the minimal "wire the trait" shim; E2-T23 owns the real
/// browser timekeeping policy (drift, throttling, suspend/resume recovery) that will build on
/// it. wasm-only: `js_sys::Date::now` links nowhere else.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
pub struct JsWallClock;

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
impl wasm_vm_core::dev::rtc::WallClock for JsWallClock {
    fn now_ns(&self) -> u64 {
        // Date.now() is f64 milliseconds; ×1e6 → ns. Negative (pre-1970) reads back as 0.
        let ms = js_sys::Date::now();
        if ms <= 0.0 {
            0
        } else {
            (ms * 1_000_000.0) as u64
        }
    }
}

/// E4-T01: the monotonic host timer the profiler samples on its cold paths, browser side —
/// `performance.now()` (high-resolution + monotonic within the realm), unlike the wall-clock
/// `JsWallClock`. Works in a Window OR a Worker (the emulator runs in a Web Worker). wasm-only.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
pub struct JsHostTimer {
    perf: web_sys::Performance,
}

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
impl JsHostTimer {
    /// `None` if no global exposes a `performance` object (then profiling can't be armed here).
    pub(crate) fn new() -> Option<JsHostTimer> {
        use wasm_bindgen::JsCast;
        let global = js_sys::global();
        let perf = if let Some(w) = global.dyn_ref::<web_sys::Window>() {
            w.performance()
        } else if let Some(s) = global.dyn_ref::<web_sys::WorkerGlobalScope>() {
            s.performance()
        } else {
            None
        }?;
        Some(JsHostTimer { perf })
    }
}

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
impl wasm_vm_core::prof::HostTimer for JsHostTimer {
    fn now_ns(&self) -> u64 {
        // performance.now() is f64 milliseconds; ×1e6 → ns. Guard the (impossible) negative.
        let ms = self.perf.now();
        if ms <= 0.0 {
            0
        } else {
            (ms * 1_000_000.0) as u64
        }
    }
}

/// CLINT guest time uses the realm-monotonic performance source, not the RTC's Unix epoch.
/// This trait adapter does not arm profiling or its entry timers.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
impl wasm_vm_core::time::MonotonicClock for JsHostTimer {
    fn now_nanos(&self) -> u64 {
        wasm_vm_core::prof::HostTimer::now_ns(self)
    }
}

/// Validate the browser selection and obtain its source BEFORE mutating the machine. The factory
/// keeps unavailable-source refusal deterministic in native tests without substituting a fake
/// source into the exported browser API.
#[cfg(all(not(feature = "zicsr-stub"), any(target_arch = "wasm32", test)))]
fn select_guest_clock(
    machine: &mut Machine,
    mode: &str,
    source: impl FnOnce() -> Option<Box<dyn wasm_vm_core::time::MonotonicClock>>,
) -> Result<(), &'static str> {
    match mode {
        "icount" => machine.set_icount_clock(),
        "paced-icount" => {
            let clock = source().ok_or("guest_clock_source_unavailable")?;
            machine.set_paced_icount_clock(clock)?;
        }
        "wall" => {
            let clock = source().ok_or("guest_clock_source_unavailable")?;
            machine.set_wall_clock(clock, wasm_vm_core::time::WallClockPolicy::DEFAULT);
        }
        _ => return Err("unsupported_guest_clock"),
    }
    Ok(())
}

#[cfg(all(test, not(feature = "zicsr-stub")))]
mod guest_clock_tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;
    use wasm_vm_core::bus::Bus;
    use wasm_vm_core::platform::virt;
    use wasm_vm_core::time::{MonotonicClock, TimeMode};

    struct Clock(Rc<Cell<u64>>);
    impl MonotonicClock for Clock {
        fn now_nanos(&self) -> u64 {
            self.0.get()
        }
    }

    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    fn paced_selection_refuses_missing_source_or_clint_without_replacing_policy() {
        let mut m = Machine::new(64 * 1024);
        let host = Rc::new(Cell::new(0));
        assert!(
            select_guest_clock(&mut m, "paced-icount", || Some(Box::new(Clock(
                host.clone()
            ))))
            .is_err()
        );
        assert_eq!(m.guest_clock_mode(), TimeMode::ICount);
        m.enable_clint(64);
        m.bus_mut().store32(virt::DRAM_BASE, 0x0000_006f).unwrap();
        m.hart_mut().regs.pc = virt::DRAM_BASE;
        m.run(7);
        let before = m.save_resume().unwrap();
        assert_eq!(
            select_guest_clock(&mut m, "paced-icount", || None),
            Err("guest_clock_source_unavailable")
        );
        assert_eq!(m.save_resume().unwrap(), before);
        select_guest_clock(&mut m, "paced-icount", || {
            Some(Box::new(Clock(host.clone())))
        })
        .unwrap();
        assert_eq!(m.guest_clock_mode(), TimeMode::PacedICount);
        assert_eq!(m.save_resume().unwrap(), before);
        host.set(90_000_000_000);
        m.run(57);
        assert_eq!(m.clint_mtime(), 1, "busy time retains the original phase");
        assert!(select_guest_clock(&mut m, "paced-icount", || None).is_err());
        assert_eq!(m.guest_clock_mode(), TimeMode::PacedICount);
    }

    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    fn selection_refuses_invalid_and_unavailable_before_mutating_active_anchor() {
        let mut m = Machine::new(64 * 1024);
        m.enable_clint(10);
        m.bus_mut().store32(virt::DRAM_BASE, 0x0000_006f).unwrap();
        m.hart_mut().regs.pc = virt::DRAM_BASE;
        assert_eq!(m.guest_clock_mode(), TimeMode::ICount);
        assert_eq!(
            select_guest_clock(&mut m, "icount", || panic!("ICount needs no source")),
            Ok(())
        );
        assert_eq!(
            select_guest_clock(&mut m, "wall", || None),
            Err("guest_clock_source_unavailable")
        );
        assert_eq!(m.guest_clock_mode(), TimeMode::ICount);
        let host = Rc::new(Cell::new(0));
        assert_eq!(
            select_guest_clock(&mut m, "wall", || Some(Box::new(Clock(host.clone())))),
            Ok(())
        );
        assert_eq!(m.guest_clock_mode(), TimeMode::WallClock);
        host.set(10_000_000);
        assert_eq!(m.run(1), RunOutcome::MaxInstrs);
        assert_eq!(m.clint_mtime(), 100_000);
        let before = m.save_resume().unwrap();
        host.set(20_000_000);
        for label in ["", "Wall", "realtime", "icount "] {
            assert_eq!(
                select_guest_clock(&mut m, label, || panic!(
                    "invalid labels cannot request a source"
                )),
                Err("unsupported_guest_clock")
            );
        }
        assert_eq!(
            select_guest_clock(&mut m, "wall", || None),
            Err("guest_clock_source_unavailable")
        );
        assert_eq!(m.save_resume().unwrap(), before);
        assert_eq!(m.guest_clock_mode(), TimeMode::WallClock);
        assert_eq!(m.run(1), RunOutcome::MaxInstrs);
        assert_eq!(
            m.clint_mtime(),
            200_000,
            "failed selection must preserve the old anchor"
        );
        assert_eq!(
            select_guest_clock(&mut m, "icount", || panic!("ICount needs no source")),
            Ok(())
        );
        host.set(u64::MAX);
        assert_eq!(m.run(10), RunOutcome::MaxInstrs);
        assert_eq!(m.clint_mtime(), 200_001);
    }

    #[cfg(target_arch = "wasm32")]
    fn linux() -> WasmLinux {
        WasmLinux::new(
            8,
            &0x0000_006fu32.to_le_bytes(), // busy guest, not a Linux boot or WFI
            &[],
            String::new(),
            js_sys::Function::new_no_args(""),
            false,
        )
        .unwrap()
    }

    #[cfg(target_arch = "wasm32")]
    fn field(state: &JsValue, name: &str) -> JsValue {
        js_sys::Reflect::get(state, &JsValue::from_str(name)).unwrap()
    }

    #[cfg(target_arch = "wasm32")]
    #[wasm_bindgen_test::wasm_bindgen_test]
    fn exported_paced_selection_preserves_lossless_time_and_truthful_source_refusal() {
        let m = linux();
        let saved = (1u64 << 53) + 71;
        m.inner
            .borrow_mut()
            .machine
            .bus_mut()
            .store64(virt::CLINT_BASE + 0xbff8, saved)
            .unwrap();
        if JsHostTimer::new().is_some() {
            m.set_guest_clock("paced-icount").unwrap();
            assert_eq!(
                field(&m.guest_clock_state().unwrap(), "mode")
                    .as_string()
                    .as_deref(),
                Some("paced-icount")
            );
            m.rebase_guest_clock().unwrap();
        } else {
            assert!(m.set_guest_clock("paced-icount").is_err());
            assert_eq!(
                field(&m.guest_clock_state().unwrap(), "mode")
                    .as_string()
                    .as_deref(),
                Some("icount")
            );
        }
        assert_eq!(
            field(&m.guest_clock_state().unwrap(), "mtime").as_string(),
            Some(saved.to_string())
        );
        m.run_chunk(10, None).unwrap();
        assert_eq!(
            field(&m.guest_clock_state().unwrap(), "mtime").as_string(),
            Some((saved + 1).to_string())
        );
    }

    /// E5-T37b: an S-mode guest that arms the SBI timer 26.8 s out and idles:
    /// `li a7, 0x54494D45; li a6, 0; lui a0, 0x10000; ecall; wfi; j .-4`.
    #[cfg(target_arch = "wasm32")]
    fn idle_linux() -> WasmLinux {
        let program: [u32; 7] = [
            0x5449_58b7, // lui  a7, 0x54495
            0xd458_8893, // addi a7, a7, -699      (a7 = "TIME")
            0x0000_0813, // addi a6, x0, 0         (set_timer)
            0x1000_0537, // lui  a0, 0x10000       (deadline: 2^28 ticks)
            0x0000_0073, // ecall
            0x1050_0073, // wfi
            0xffdf_f06f, // jal  x0, -4
        ];
        let bytes: Vec<u8> = program.iter().flat_map(|w| w.to_le_bytes()).collect();
        WasmLinux::new(
            8,
            &bytes,
            &[],
            String::new(),
            js_sys::Function::new_no_args(""),
            false,
        )
        .unwrap()
    }

    #[cfg(target_arch = "wasm32")]
    #[wasm_bindgen_test::wasm_bindgen_test]
    fn exported_paced_idle_policy_is_strict_and_reports_a_waiting_guest() {
        let m = idle_linux();
        let retired = |res: &JsValue| field(res, "retired").as_f64().unwrap();
        // Refused before anything changes: non-boolean yield, and a lag that is not a finite
        // number of milliseconds in range.
        let object = js_sys::Object::new();
        for (yield_to_host, lag) in [
            (JsValue::from_f64(1.0), JsValue::UNDEFINED),
            (JsValue::from_str("true"), JsValue::UNDEFINED),
            (JsValue::NULL, JsValue::from_f64(50.0)),
            (JsValue::UNDEFINED, JsValue::from_f64(50.0)),
            (JsValue::TRUE, JsValue::from_f64(-1.0)),
            (JsValue::TRUE, JsValue::from_f64(f64::NAN)),
            (JsValue::TRUE, JsValue::from_f64(f64::INFINITY)),
            (JsValue::TRUE, JsValue::from_f64(3_600_000.5)),
            (JsValue::TRUE, JsValue::from_str("50")),
            (JsValue::TRUE, JsValue::TRUE),
            (JsValue::TRUE, object.into()),
        ] {
            assert!(m.set_paced_idle_policy(yield_to_host, lag).is_err());
            assert!(!m.inner.borrow().machine.paced_idle_yield());
        }
        assert_eq!(m.take_idle_wait_ms().unwrap(), 0.0);
        // Node has neither a Window nor a WorkerGlobalScope, so the module finds no host clock
        // there and the paced clock cannot be selected. Give this test's realm one — node's own
        // monotonic `performance`, under the name the module looks for — and take it away at
        // the end, so the test of the refusal without a host clock still runs in such a realm.
        let shimmed = JsHostTimer::new().is_none();
        if shimmed {
            js_sys::eval(
                "globalThis.WorkerGlobalScope = class { static [Symbol.hasInstance](v) { return v === globalThis; } };",
            )
            .unwrap();
        }
        assert!(JsHostTimer::new().is_some(), "a host clock for this test");
        m.set_guest_clock("paced-icount").unwrap();
        for lag in [
            JsValue::UNDEFINED,
            JsValue::NULL,
            JsValue::from_f64(0.0),
            JsValue::from_f64(50.0),
        ] {
            m.set_paced_idle_policy(JsValue::TRUE, lag).unwrap();
            assert!(m.inner.borrow().machine.paced_idle_yield());
        }
        // The guest arms its timer and idles: the slice ends at the waiting wfi with almost all
        // of its budget unused — four instructions that load the call's arguments and the wfi
        // (the SBI call is served by the built-in SBI and is not a guest retirement) — and the
        // wait is the rest of the 26.8 s.
        assert_eq!(retired(&m.run_chunk(100_000, None).unwrap()), 5.0);
        let wait = m.take_idle_wait_ms().unwrap();
        assert!(wait > 20_000.0 && wait <= 26_843.6, "wait {wait} ms");
        assert_eq!(m.take_idle_wait_ms().unwrap(), 0.0, "reported once");
        // Again without sleeping: one pass of the idle loop, the wait reported again.
        assert_eq!(retired(&m.run_chunk(100_000, None).unwrap()), 2.0);
        assert!(m.take_idle_wait_ms().unwrap() > 20_000.0);
        // Without the opt-in the same guest spins through its whole budget and reports nothing.
        m.set_paced_idle_policy(JsValue::FALSE, JsValue::NULL)
            .unwrap();
        assert_eq!(retired(&m.run_chunk(5_000, None).unwrap()), 5_000.0);
        assert_eq!(m.take_idle_wait_ms().unwrap(), 0.0);
        // Back in pure ICount the policy is inert: the idle jump reaches the deadline at once.
        m.set_guest_clock("icount").unwrap();
        m.set_paced_idle_policy(JsValue::TRUE, JsValue::from_f64(50.0))
            .unwrap();
        assert_eq!(retired(&m.run_chunk(5_000, None).unwrap()), 5_000.0);
        assert_eq!(m.take_idle_wait_ms().unwrap(), 0.0);
        if shimmed {
            js_sys::eval("delete globalThis.WorkerGlobalScope").unwrap();
            assert!(JsHostTimer::new().is_none());
        }
    }

    #[cfg(target_arch = "wasm32")]
    #[wasm_bindgen_test::wasm_bindgen_test]
    fn exported_clock_selection_preserves_default_and_reports_unavailable_source() {
        let m = linux();
        let initial = m.guest_clock_state().unwrap();
        assert_eq!(
            field(&initial, "mode").as_string().as_deref(),
            Some("icount")
        );
        assert_eq!(field(&initial, "mtime").as_string().as_deref(), Some("0"));
        assert_eq!(field(&initial, "timebaseHz").as_f64(), Some(10_000_000.0));
        assert_eq!(field(&initial, "clockDiv").as_f64(), Some(10.0));
        assert!(m.set_guest_clock("invalid").is_err());
        m.set_guest_clock("icount").unwrap();
        m.rebase_guest_clock().unwrap();
        assert_eq!(
            field(&m.guest_clock_state().unwrap(), "mtime"),
            field(&initial, "mtime")
        );
        // Node has no Window/Worker performance source. A real browser/worker must use the real
        // adapter; the coordinator's browser proof asserts that wall selection actually succeeds.
        if JsHostTimer::new().is_some() {
            m.set_guest_clock("wall").unwrap();
            assert_eq!(
                field(&m.guest_clock_state().unwrap(), "mode")
                    .as_string()
                    .as_deref(),
                Some("wall")
            );
        } else {
            assert!(m.set_guest_clock("wall").is_err());
            assert_eq!(
                field(&m.guest_clock_state().unwrap(), "mode"),
                field(&initial, "mode")
            );
        }
    }

    #[cfg(target_arch = "wasm32")]
    #[wasm_bindgen_test::wasm_bindgen_test]
    fn exported_state_is_lossless_readonly_and_blob_restore_rebases_only_on_success() {
        let m = linux();
        let host = Rc::new(Cell::new(0));
        let saved_mtime = (1u64 << 53) + 37;
        {
            let mut inner = m.inner.borrow_mut();
            inner
                .machine
                .bus_mut()
                .store64(virt::CLINT_BASE + 0xbff8, saved_mtime)
                .unwrap();
            inner.machine.set_wall_clock(
                Box::new(Clock(host.clone())),
                wasm_vm_core::time::WallClockPolicy::DEFAULT,
            );
        }
        let blob = js_sys::Uint8Array::new(&m.save_snapshot().unwrap()).to_vec();
        host.set(600_000_000_000);
        let state = m.guest_clock_state().unwrap();
        assert_eq!(
            field(&state, "mtime").as_string(),
            Some(saved_mtime.to_string())
        );
        assert_eq!(
            js_sys::Uint8Array::new(&m.save_snapshot().unwrap()).to_vec(),
            blob
        );
        m.rebase_guest_clock().unwrap();
        m.run_chunk(1, None).unwrap();
        assert_eq!(
            field(&m.guest_clock_state().unwrap(), "mtime").as_string(),
            Some(saved_mtime.to_string())
        );
        host.set(600_001_000_000);
        m.run_chunk(1, None).unwrap();
        assert_eq!(m.inner.borrow().machine.clint_mtime(), saved_mtime + 10_000);
        m.load_snapshot_blob(blob.clone()).unwrap();
        assert_eq!(m.inner.borrow().machine.clint_mtime(), saved_mtime);
        host.set(600_002_000_000);
        assert!(m.load_snapshot_blob(vec![0]).is_err());
        assert!(m.set_guest_clock("invalid").is_err());
        m.run_chunk(1, None).unwrap();
        assert_eq!(m.inner.borrow().machine.clint_mtime(), saved_mtime + 10_000);
        // Also cover a fresh WASM wrapper with a distinct source/epoch and topology from assembly.
        let fresh = linux();
        let fresh_host = Rc::new(Cell::new(17_000_000_000));
        fresh.inner.borrow_mut().machine.set_wall_clock(
            Box::new(Clock(fresh_host.clone())),
            wasm_vm_core::time::WallClockPolicy::DEFAULT,
        );
        fresh.load_snapshot_blob(blob).unwrap();
        fresh_host.set(17_001_000_000);
        fresh.run_chunk(1, None).unwrap();
        assert_eq!(
            fresh.inner.borrow().machine.clint_mtime(),
            saved_mtime + 10_000
        );
    }

    #[cfg(target_arch = "wasm32")]
    #[wasm_bindgen_test::wasm_bindgen_test]
    fn seeded_linux_wrapper_uses_raw_resume_identity_without_snapshot_store() {
        use wasm_vm_storage::{ImageManifest, Layout, OverlayDelta};

        let manifest = ImageManifest::from_image(&[], 4096, Layout::Split).unwrap();
        let base = manifest.base_hash();
        let delta = OverlayDelta {
            image_len: manifest.image_len,
            base_binding: base,
            generation: 23,
            blocks: Vec::new(),
        };
        let vm = WasmLinux::new_chunked_disk_seeded(
            8,
            &0x0000_006fu32.to_le_bytes(),
            &manifest.to_json(),
            String::new(),
            0,
            Vec::new(),
            String::new(),
            js_sys::Function::new_no_args(""),
            false,
            delta.to_bytes(),
        )
        .unwrap();

        assert!(vm.inner.borrow().snapshot_base.is_none());
        assert_eq!(vm.inner.borrow().resume_base, Some(base));
        let blob = js_sys::Uint8Array::new(&vm.save_snapshot().unwrap()).to_vec();
        assert_eq!(
            vm.restore_decision_code(Some(blob.clone()), 23.0).unwrap(),
            "resume"
        );
        assert_eq!(
            vm.restore_decision_code(Some(blob.clone()), 22.0).unwrap(),
            "stale"
        );
        vm.load_snapshot_blob(blob).unwrap();
    }
}

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
fn set_machine_profiling(machine: &mut Machine, on: bool) -> bool {
    if on {
        let Some(timer) = JsHostTimer::new() else {
            return false;
        };
        machine.set_host_timer(std::rc::Rc::new(timer));
    } else {
        machine.set_profiling(false);
    }
    true
}

/// E5-T19d: the browser's monotonic performance clock also drives virtio-snd queue pacing. It is
/// deliberately the same realm-local source used by profiling, so a guest playback transfer can
/// never be completed in a burst merely because the emulator yielded to JavaScript.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
impl wasm_vm_core::dev::virtio::snd::AudioClock for JsHostTimer {
    fn now_ns(&self) -> u64 {
        let ms = self.perf.now();
        if ms <= 0.0 {
            0
        } else {
            (ms * 1_000_000.0) as u64
        }
    }
}

/// E5-T20e: the browser-side producer for the AudioWorklet ring. The guest transport still calls
/// the core `AudioSink` trait with interleaved S16 frames; this adapter only marshals those frames
/// into the already-established f32 SPSC ring and never calls back into page JavaScript.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
struct SharedAudioSink {
    header: js_sys::Int32Array,
    samples: js_sys::Float32Array,
    capacity_frames: u32,
    sample_rate_hz: u32,
}

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
impl SharedAudioSink {
    const HEADER_WORDS: u32 = 10;
    const HEADER_BYTES: u32 = Self::HEADER_WORDS * 4;
    const CHANNELS: u32 = 2;
    const MAGIC: i32 = 0x4155_5247;
    const VERSION: i32 = 1;
    const WRITE_INDEX: u32 = 0;
    const READ_INDEX: u32 = 1;
    const FILL_FRAMES: u32 = 2;
    const CAPACITY_FRAMES: u32 = 3;
    const WRITE_SLOT: u32 = 4;
    const READ_SLOT: u32 = 5;
    const MAGIC_INDEX: u32 = 6;
    const VERSION_INDEX: u32 = 7;
    const CHANNELS_INDEX: u32 = 8;

    fn invalid(message: &str) -> JsError {
        JsError::new(message)
    }

    fn load(header: &js_sys::Int32Array, index: u32) -> Result<i32, JsError> {
        js_sys::Atomics::load(header, index)
            .map_err(|_| Self::invalid("audio ring atomic load failed"))
    }

    fn new(
        shared_buffer: js_sys::SharedArrayBuffer,
        capacity_frames: u32,
        sample_rate_hz: u32,
    ) -> Result<Self, JsError> {
        if capacity_frames == 0 || capacity_frames > i32::MAX as u32 {
            return Err(Self::invalid(
                "audio ring capacity is outside the supported range",
            ));
        }
        if !matches!(sample_rate_hz, 44_100 | 48_000) {
            return Err(Self::invalid(
                "audio ring sample rate must be 44100 or 48000 Hz",
            ));
        }
        let payload_bytes = capacity_frames
            .checked_mul(Self::CHANNELS)
            .and_then(|samples| samples.checked_mul(4))
            .ok_or_else(|| Self::invalid("audio ring payload size overflow"))?;
        let expected_bytes = Self::HEADER_BYTES
            .checked_add(payload_bytes)
            .ok_or_else(|| Self::invalid("audio ring byte length overflow"))?;
        if shared_buffer.byte_length() != expected_bytes {
            return Err(Self::invalid(
                "audio ring byte length does not match capacity",
            ));
        }

        let buffer: JsValue = shared_buffer.into();
        let header =
            js_sys::Int32Array::new_with_byte_offset_and_length(&buffer, 0, Self::HEADER_WORDS);
        if Self::load(&header, Self::MAGIC_INDEX)? != Self::MAGIC
            || Self::load(&header, Self::VERSION_INDEX)? != Self::VERSION
            || Self::load(&header, Self::CHANNELS_INDEX)? != Self::CHANNELS as i32
            || Self::load(&header, Self::CAPACITY_FRAMES)? != capacity_frames as i32
        {
            return Err(Self::invalid("audio ring header metadata does not match"));
        }

        let fill = Self::load(&header, Self::FILL_FRAMES)?;
        let write_slot = Self::load(&header, Self::WRITE_SLOT)?;
        let read_slot = Self::load(&header, Self::READ_SLOT)?;
        if fill < 0
            || fill as u32 > capacity_frames
            || write_slot < 0
            || write_slot as u32 >= capacity_frames
            || read_slot < 0
            || read_slot as u32 >= capacity_frames
        {
            return Err(Self::invalid("audio ring cursors are outside their bounds"));
        }
        let write_index = Self::load(&header, Self::WRITE_INDEX)? as u32;
        let read_index = Self::load(&header, Self::READ_INDEX)? as u32;
        let distance = write_index.wrapping_sub(read_index);
        if (fill as u32 != capacity_frames && distance != fill as u32)
            || (fill as u32 == capacity_frames && distance != 0 && distance != capacity_frames)
        {
            return Err(Self::invalid("audio ring counters do not match fill"));
        }

        let samples = js_sys::Float32Array::new_with_byte_offset_and_length(
            &buffer,
            Self::HEADER_BYTES,
            capacity_frames
                .checked_mul(Self::CHANNELS)
                .ok_or_else(|| Self::invalid("audio ring sample length overflow"))?,
        );
        Ok(Self {
            header,
            samples,
            capacity_frames,
            sample_rate_hz,
        })
    }
}

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
impl wasm_vm_core::dev::virtio::snd::AudioSink for SharedAudioSink {
    fn push(
        &mut self,
        frames: &[i16],
        sample_rate_hz: u32,
    ) -> Result<(), wasm_vm_core::dev::virtio::snd::AudioSinkError> {
        use wasm_vm_core::dev::virtio::snd::AudioSinkError;

        if sample_rate_hz != self.sample_rate_hz || !frames.len().is_multiple_of(2) {
            return Err(AudioSinkError::Failed);
        }
        let frame_count = frames.len() / 2;
        if frame_count == 0 {
            return Ok(());
        }
        let Ok(fill) = js_sys::Atomics::load(&self.header, Self::FILL_FRAMES) else {
            return Err(AudioSinkError::Failed);
        };
        if fill < 0 || fill as u32 > self.capacity_frames {
            return Err(AudioSinkError::Failed);
        }
        let frame_count = match u32::try_from(frame_count) {
            Ok(count) if count <= self.capacity_frames.saturating_sub(fill as u32) => count,
            _ => return Err(AudioSinkError::Failed),
        };
        let Ok(mut write_slot) = js_sys::Atomics::load(&self.header, Self::WRITE_SLOT) else {
            return Err(AudioSinkError::Failed);
        };
        if write_slot < 0 || write_slot as u32 >= self.capacity_frames {
            return Err(AudioSinkError::Failed);
        }

        for frame in 0..frame_count as usize {
            let sample_index = write_slot as u32 * Self::CHANNELS;
            self.samples
                .set_index(sample_index, frames[frame * 2] as f32 / 32_768.0);
            self.samples
                .set_index(sample_index + 1, frames[frame * 2 + 1] as f32 / 32_768.0);
            write_slot += 1;
            if write_slot as u32 == self.capacity_frames {
                write_slot = 0;
            }
        }

        let Ok(write_index) = js_sys::Atomics::load(&self.header, Self::WRITE_INDEX) else {
            return Err(AudioSinkError::Failed);
        };
        if js_sys::Atomics::store(&self.header, Self::WRITE_SLOT, write_slot).is_err()
            || js_sys::Atomics::store(
                &self.header,
                Self::WRITE_INDEX,
                write_index.wrapping_add(frame_count as i32),
            )
            .is_err()
            || js_sys::Atomics::add(&self.header, Self::FILL_FRAMES, frame_count as i32).is_err()
        {
            return Err(AudioSinkError::Failed);
        }
        Ok(())
    }
}

/// E5-T21d: consumer-side adapter for the reversed microphone ring. The AudioWorklet publishes
/// stereo f32 frames; the guest-facing virtio-snd contract consumes bounded interleaved S16 frames.
/// This adapter performs the conversion in the wasm run loop without calling back into JavaScript,
/// and a short ring read is deliberately reported as a paced XRUN so the core zero-fills the rest.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
struct SharedAudioCapture {
    header: js_sys::Int32Array,
    samples: js_sys::Float32Array,
    capacity_frames: u32,
    sample_rate_hz: u32,
}

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
impl SharedAudioCapture {
    fn new(
        shared_buffer: js_sys::SharedArrayBuffer,
        capacity_frames: u32,
        sample_rate_hz: u32,
    ) -> Result<Self, JsError> {
        // Reuse the production ring validator, then move its typed views into the reversed-role
        // adapter. Both playback and capture therefore reject the same malformed SAB header.
        let ring = SharedAudioSink::new(shared_buffer, capacity_frames, sample_rate_hz)?;
        Ok(Self {
            header: ring.header,
            samples: ring.samples,
            capacity_frames: ring.capacity_frames,
            sample_rate_hz: ring.sample_rate_hz,
        })
    }

    fn sample_to_s16(sample: f32) -> i16 {
        if !sample.is_finite() {
            return 0;
        }
        (sample.clamp(-1.0, 0.999_969_5) * 32_768.0).round() as i16
    }
}

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
impl wasm_vm_core::dev::virtio::snd::AudioCaptureSource for SharedAudioCapture {
    fn pull(
        &mut self,
        frames: &mut [i16],
        sample_rate_hz: u32,
        channels: u8,
    ) -> Result<usize, wasm_vm_core::dev::virtio::snd::AudioCaptureError> {
        use wasm_vm_core::dev::virtio::snd::AudioCaptureError;

        if sample_rate_hz != self.sample_rate_hz
            || !matches!(channels, 1 | 2)
            || !frames.len().is_multiple_of(usize::from(channels))
        {
            return Err(AudioCaptureError::Failed);
        }
        let requested_frames = frames.len() / usize::from(channels);
        if requested_frames == 0 {
            return Ok(0);
        }
        let Ok(fill) = js_sys::Atomics::load(&self.header, SharedAudioSink::FILL_FRAMES) else {
            return Err(AudioCaptureError::Failed);
        };
        if fill < 0 || fill as u32 > self.capacity_frames {
            return Err(AudioCaptureError::Failed);
        }
        let count = requested_frames.min(fill as usize);
        if count == 0 {
            return Ok(0);
        }
        let Ok(mut read_slot) = js_sys::Atomics::load(&self.header, SharedAudioSink::READ_SLOT)
        else {
            return Err(AudioCaptureError::Failed);
        };
        if read_slot < 0 || read_slot as u32 >= self.capacity_frames {
            return Err(AudioCaptureError::Failed);
        }
        let Ok(read_index) = js_sys::Atomics::load(&self.header, SharedAudioSink::READ_INDEX)
        else {
            return Err(AudioCaptureError::Failed);
        };
        for frame in 0..count {
            let sample_index = read_slot as u32 * SharedAudioSink::CHANNELS;
            let left = Self::sample_to_s16(self.samples.get_index(sample_index));
            if channels == 1 {
                frames[frame] = left;
            } else {
                frames[frame * 2] = left;
                frames[frame * 2 + 1] =
                    Self::sample_to_s16(self.samples.get_index(sample_index + 1));
            }
            read_slot += 1;
            if read_slot as u32 == self.capacity_frames {
                read_slot = 0;
            }
        }
        if js_sys::Atomics::store(&self.header, SharedAudioSink::READ_SLOT, read_slot).is_err()
            || js_sys::Atomics::store(
                &self.header,
                SharedAudioSink::READ_INDEX,
                read_index.wrapping_add(count as i32),
            )
            .is_err()
            || js_sys::Atomics::sub(&self.header, SharedAudioSink::FILL_FRAMES, count as i32)
                .is_err()
        {
            return Err(AudioCaptureError::Failed);
        }
        Ok(count)
    }
}

/// E5-T20e: a render-clock view shared by the guest pacing service and the AudioWorklet. The
/// worklet advances the frame cell after each render quantum; using the delta from attachment
/// avoids treating the shared uint32 counter as an absolute wall-clock value.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
struct SharedAudioClock {
    frames: js_sys::Int32Array,
    origin_frames: u32,
    sample_rate_hz: u32,
}

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
impl SharedAudioClock {
    fn new(clock_buffer: js_sys::SharedArrayBuffer, sample_rate_hz: u32) -> Result<Self, JsError> {
        if !matches!(sample_rate_hz, 44_100 | 48_000) || clock_buffer.byte_length() < 4 {
            return Err(JsError::new("audio clock buffer or sample rate is invalid"));
        }
        let buffer: JsValue = clock_buffer.into();
        let frames = js_sys::Int32Array::new_with_byte_offset_and_length(&buffer, 0, 1);
        let origin_frames = js_sys::Atomics::load(&frames, 0)
            .map_err(|_| JsError::new("audio clock atomic load failed"))?
            as u32;
        Ok(Self {
            frames,
            origin_frames,
            sample_rate_hz,
        })
    }
}

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
impl wasm_vm_core::dev::virtio::snd::AudioClock for SharedAudioClock {
    fn now_ns(&self) -> u64 {
        let current = js_sys::Atomics::load(&self.frames, 0)
            .map(|frames| frames as u32)
            .unwrap_or(self.origin_frames);
        let elapsed_frames = current.wrapping_sub(self.origin_frames) as u64;
        elapsed_frames
            .saturating_mul(1_000_000_000)
            .checked_div(u64::from(self.sample_rate_hz))
            .unwrap_or(u64::MAX)
    }
}

/// E2-T21: a browser-side unmodified-Linux boot. Unlike [`WasmMachine`] (bare-metal ELF + a
/// Uart0 stub), this assembles the full `virt` platform (CLINT/PLIC/16550/virtio/goldfish-RTC/
/// syscon/built-in SBI) via the SHARED [`Machine::place_and_boot`] and boots a kernel `Image`
/// + optional initramfs. Console is chunked: all guest output (SBI `earlycon` + the 16550
/// `ttyS0`) accumulates in a buffer that each `runChunk` flushes to a JS callback as one
/// `Uint8Array`; host keystrokes queued via `sendInput` feed the 16550 RX. The JS host drives
/// the machine off `requestAnimationFrame`/`setTimeout` (workers/SAB are Epic 4).
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
#[wasm_bindgen]
pub struct WasmLinux {
    inner: std::rc::Rc<RefCell<LinuxInner>>,
    #[cfg(feature = "virgl-renderer")]
    gpu_mailbox: RefCell<Option<wasm_vm_core::dev::virtio::gpu::submit3d::Submit3dMailbox>>,
    #[cfg(feature = "virgl-renderer")]
    gpu_session_stopped: std::rc::Rc<core::cell::Cell<bool>>,
}

#[cfg(all(test, target_arch = "wasm32", not(feature = "zicsr-stub")))]
mod display_tests;

/// A single owned Wasm allocation filled by bounded decompressor chunks. It exposes no raw
/// pointer or full-size JS export; ownership is consumed exactly once at restore.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
#[wasm_bindgen]
pub struct SnapshotBuffer {
    staging: snapshot_staging::SnapshotStaging,
}
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
#[wasm_bindgen]
impl SnapshotBuffer {
    #[wasm_bindgen(constructor)]
    pub fn new(expected: u32) -> Result<SnapshotBuffer, JsError> {
        Ok(Self {
            staging: snapshot_staging::SnapshotStaging::new(expected as usize)
                .map_err(JsError::new)?,
        })
    }
    /// Uint8Array is a JS handle, not Vec<u8>: copy directly into the one staging allocation.
    pub fn append(&mut self, chunk: js_sys::Uint8Array) -> Result<(), JsError> {
        self.staging
            .append_with(chunk.length() as usize, |out| chunk.copy_to(out))
            .map_err(JsError::new)
    }
    #[wasm_bindgen(js_name = byteLength)]
    pub fn byte_length(&self) -> u32 {
        self.staging.bytes().len() as u32
    }
    pub fn sha256(&self) -> String {
        let mut out = String::with_capacity(64);
        for byte in Sha256::digest(self.staging.bytes()) {
            let _ = write!(out, "{byte:02x}");
        }
        out
    }
}

/// E3-T12d build-stable snapshot identity: the crate version zero-padded into 32 bytes. Changes across
/// releases so a snapshot taken by a different build fails the coherence guard (a `CoreHashMismatch`
/// cold boot). A semantic change WITHIN one published version is out of scope (documented); a git-hash
/// identity is a future refinement.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
fn build_core_hash() -> [u8; 32] {
    let v = env!("CARGO_PKG_VERSION").as_bytes();
    let mut h = [0u8; 32];
    let n = v.len().min(32);
    h[..n].copy_from_slice(&v[..n]);
    h
}

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
struct LinuxInner {
    machine: Machine,
    session_kernel: [u8; 32],
    session_has_initrd: bool,
    session_has_mic: bool,
    audio_attached: bool,
    capture_attached: bool,
    display_attached: bool,
    uart: std::rc::Rc<RefCell<wasm_vm_core::dev::uart16550::Uart16550>>,
    out: std::rc::Rc<RefCell<Vec<u8>>>,
    output: js_sys::Function,
    pending: std::collections::VecDeque<u8>,
    input_capture: Option<session_input::InputCapture>,
    unrecorded_input: Option<session_input::UnrecordedInputProgress>,
    exact_session: Option<bool>,
    exact_image_len: Option<u64>,
    exact_gpu: bool,
    exact_driver: Option<wasm_vm_core::session_replay::ReplayDriver>,
    owned_http: Option<wasm_vm_slirp::session_http::OwnedSessionHttp>,
    finished: Option<String>,
    /// E3-T02 lazy-fetch state, present only for a `newChunkedDisk` boot (`None` otherwise). Held in
    /// an `Rc` so `fetchPending` can clone it out and `await` without keeping the inner borrow.
    fetch: Option<std::rc::Rc<http_fetch::FetchState>>,
    /// E3-T05 durable-persistence state, present only for a `newChunkedDiskPersistent` boot: the
    /// IndexedDB store (`Clone`), the shared persist queue the overlay records writes into, and the
    /// immutable metadata identity used to stamp the next durable generation.
    persist: Option<(
        idb_store::IdbStore,
        wasm_vm_storage::SharedPersistQueue,
        wasm_vm_storage::OverlayMeta,
    )>,
    /// E3-T10: the chunked backend's shared read-only flag, so `setDiskReadOnly` can flip the
    /// disk live (the "continue read-only" choice after a storage-quota hit). `None` off the
    /// persistent path.
    disk_ro: Option<std::rc::Rc<std::cell::Cell<bool>>>,
    /// The actual COW backend shared with the machine, for immutable disk captures.
    checkpoint_disk: Option<Box<dyn chunked::DiskSnapshot>>,
    /// E3-T21c: bounded browser producer/consumer queues plus the shared slirp backend handle.
    /// Present only for slirp boots; the emulator still owns the sole `NetBackend` adapter.
    file_transfers: Option<browser_file_transfer::BrowserFileTransfers>,
    /// E3-T12d: the base-image binding for the durable resume-snapshot store. Persistent snapshot
    /// APIs use this field for their namespace and expected `base_image_hash`; raw whole-machine
    /// resume wrappers use `resume_base` instead, so seeded in-memory boots can restore without
    /// enabling the persistent snapshot store.
    snapshot_base: Option<[u8; 32]>,
    /// Raw whole-machine resume identity, independent of the IndexedDB snapshot namespace. Seeded
    /// in-memory boots populate this while keeping `snapshot_base` unset, so raw resume wrappers
    /// work without enabling persistence APIs.
    resume_base: Option<[u8; 32]>,
    /// E3-T12d: the persistent tab's Web Lock ownership. Read-only contenders may inspect the
    /// snapshot store, but must never save or import into the writer's namespace.
    snapshot_read_only: bool,
    /// E3-T12d: storage writes that passed the ownership check and are still awaiting IndexedDB.
    /// Lease relinquishment fences new operations, then waits for this counter before releasing
    /// the Web Lock so an already-started save cannot outlive its writer.
    snapshot_write_count: std::rc::Rc<std::cell::Cell<u32>>,
}

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
fn finish_snapshot_write(count: &std::rc::Rc<std::cell::Cell<u32>>) {
    count.set(count.get().saturating_sub(1));
}

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
async fn wait_for_snapshot_writes(count: std::rc::Rc<std::cell::Cell<u32>>) {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    while count.get() != 0 {
        // A timer yield lets the IndexedDB task that owns the in-flight transaction run. A
        // Promise.resolve loop would remain in the microtask queue and could starve that event.
        let promise = js_sys::Promise::new(&mut |resolve, _reject| {
            let global = js_sys::global();
            let callback = resolve.unchecked_ref::<js_sys::Function>();
            let scheduled = if let Some(window) = global.dyn_ref::<web_sys::Window>() {
                window
                    .set_timeout_with_callback_and_timeout_and_arguments_0(callback, 0)
                    .is_ok()
            } else if let Some(scope) = global.dyn_ref::<web_sys::WorkerGlobalScope>() {
                scope
                    .set_timeout_with_callback_and_timeout_and_arguments_0(callback, 0)
                    .is_ok()
            } else {
                false
            };
            if !scheduled {
                let _ = resolve.call0(&JsValue::UNDEFINED);
            }
        });
        let _ = JsFuture::from(promise).await;
    }
}

/// Which block device (if any) backs the boot: none (initramfs), an in-memory image, or a lazily
/// fetched chunked image (E3-T02).
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
enum DiskChoice {
    None,
    Mem(Vec<u8>),
    /// Exact software-session ownership: the core block broker holds the immutable manifest and
    /// its local COW state; no ordinary chunk cache, persistence queue or live network is opened.
    ExactSession {
        manifest: wasm_vm_storage::ImageManifest,
        mode: wasm_vm_core::session_profile::ExecutionMode,
        gpu: bool,
    },
    Chunked {
        manifest: wasm_vm_storage::ImageManifest,
        base_url: String,
        /// E3-T03 cache byte budget.
        budget: u64,
        /// E3-T03 boot profile: ordered chunks to prefetch (empty if none).
        profile: Vec<usize>,
    },
    /// A fresh in-memory COW disk whose overlay is populated from a validated shipped delta.
    /// Unlike `ChunkedPersistent`, this path never opens IndexedDB or carries persistence state.
    ChunkedSeeded {
        manifest: wasm_vm_storage::ImageManifest,
        base_url: String,
        budget: u64,
        profile: Vec<usize>,
        overlay: wasm_vm_storage::MemOverlay,
        generation: u64,
    },
    /// E4-T28e: a lazy Alpine root disk plus a read-only, fully resident secondary virtio-blk
    /// drive. The browser proof uses this for the pinned GCC overlay; it lives after the stable
    /// net/rng/keyboard/tablet/mouse slots, while Linux still enumerates the only two block devices
    /// as `/dev/vda` and `/dev/vdb`.
    ChunkedWithExtra {
        manifest: wasm_vm_storage::ImageManifest,
        base_url: String,
        budget: u64,
        profile: Vec<usize>,
        extra_disk: Vec<u8>,
    },
    /// E3-T05: like `Chunked`, but the overlay is a `WriteBackOverlay` (loaded from IndexedDB, sharing
    /// a persist queue) so guest writes survive a reload.
    ChunkedPersistent {
        manifest: wasm_vm_storage::ImageManifest,
        base_url: String,
        budget: u64,
        profile: Vec<usize>,
        /// Blocks loaded from the durable store on reopen (already persisted).
        loaded: alloc_map::BlockMap,
        idb: idb_store::IdbStore,
        queue: wasm_vm_storage::SharedPersistQueue,
        /// Generation read from the durable overlay metadata on reopen.
        generation: u64,
        /// E3-T09: another tab holds the writer Web Lock — reject writes at the backend seam,
        /// advertise VIRTIO_BLK_F_RO, and register NO persist pump.
        read_only: bool,
    },
}

/// A small alias module so the enum variant's type reads cleanly.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
mod alloc_map {
    pub type BlockMap = std::collections::BTreeMap<u64, [u8; wasm_vm_storage::OVERLAY_BLOCK]>;
}

/// Console sink that accumulates guest bytes into a shared buffer (drained per `runChunk`).
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
struct BufSink {
    buf: std::rc::Rc<RefCell<Vec<u8>>>,
}
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
impl ConsoleSink for BufSink {
    fn put_byte(&mut self, b: u8) {
        self.buf.borrow_mut().push(b);
    }
}

/// E5-T06d/E5-T07c: synchronous browser presentation adapter. The GPU service owns the
/// guest-backed pixels only for the duration of this call; the page-side PresentationController
/// immediately copies the typed view before returning, so replay never retains a borrowed
/// wasm-memory slice. The core may narrow `rect` to the changed transfer bounds after the first
/// full frame; `resourceWidth`/`resourceHeight` and `format` still describe the complete resource.
#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
struct JsFrameSink {
    callback: js_sys::Function,
}

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
impl JsFrameSink {
    fn set_u32(object: &js_sys::Object, name: &str, value: u32) {
        let _ = js_sys::Reflect::set(
            object,
            &JsValue::from_str(name),
            &JsValue::from_f64(value as f64),
        );
    }

    /// Emit a cursor update/move through the existing synchronous display callback.  MOVE_CURSOR
    /// passes an empty view so the page can update only transform/style state and never re-encode
    /// the resource at pointer-reporting frequency.
    fn emit_cursor(
        &self,
        event_type: &str,
        state: wasm_vm_core::dev::virtio::gpu::CursorState,
        format: Option<u32>,
        resource_width: u32,
        resource_height: u32,
        pixels: &[u32],
    ) {
        let frame = js_sys::Object::new();
        let state_object = js_sys::Object::new();
        let pos_object = js_sys::Object::new();
        Self::set_u32(&pos_object, "scanoutId", state.pos.scanout_id);
        Self::set_u32(&pos_object, "x", state.pos.x);
        Self::set_u32(&pos_object, "y", state.pos.y);
        let _ = js_sys::Reflect::set(
            &state_object,
            &JsValue::from_str("resourceId"),
            &JsValue::from_f64(state.resource_id as f64),
        );
        Self::set_u32(&state_object, "hotX", state.hot_x);
        Self::set_u32(&state_object, "hotY", state.hot_y);
        let _ = js_sys::Reflect::set(
            &state_object,
            &JsValue::from_str("pos"),
            pos_object.as_ref(),
        );
        let _ = js_sys::Reflect::set(
            &frame,
            &JsValue::from_str("type"),
            &JsValue::from_str(event_type),
        );
        let _ = js_sys::Reflect::set(&frame, &JsValue::from_str("state"), state_object.as_ref());
        let _ = js_sys::Reflect::set(
            &frame,
            &JsValue::from_str("format"),
            &format
                .map(|value| JsValue::from_f64(value as f64))
                .unwrap_or(JsValue::NULL),
        );
        Self::set_u32(&frame, "resourceWidth", resource_width);
        Self::set_u32(&frame, "resourceHeight", resource_height);
        // `view` is safe here because the callback is synchronous and the page copies update
        // pixels before it returns. MOVE_CURSOR supplies an empty view by contract.
        let pixel_view = unsafe { js_sys::Uint32Array::view(pixels) };
        let _ = js_sys::Reflect::set(&frame, &JsValue::from_str("pixels"), pixel_view.as_ref());
        let _ = self.callback.call1(&JsValue::NULL, &frame);
    }
}

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
impl wasm_vm_core::dev::virtio::gpu::FrameSink for JsFrameSink {
    fn tracks_transferred_damage(&self) -> bool {
        true
    }

    fn flush(
        &mut self,
        scanout: Option<u32>,
        format: u32,
        rect: wasm_vm_core::dev::virtio::gpu::Rect,
        resource_width: u32,
        resource_height: u32,
        pixels: &[u32],
    ) {
        let frame = js_sys::Object::new();
        let rect_object = js_sys::Object::new();
        let set = |object: &js_sys::Object, name: &str, value: u32| {
            let _ = js_sys::Reflect::set(
                object,
                &JsValue::from_str(name),
                &JsValue::from_f64(value as f64),
            );
        };
        set(&rect_object, "x", rect.x);
        set(&rect_object, "y", rect.y);
        set(&rect_object, "width", rect.width);
        set(&rect_object, "height", rect.height);
        let _ = js_sys::Reflect::set(
            &frame,
            &JsValue::from_str("scanout"),
            &scanout
                .map(|value| JsValue::from_f64(value as f64))
                .unwrap_or(JsValue::NULL),
        );
        let _ = js_sys::Reflect::set(&frame, &JsValue::from_str("rect"), rect_object.as_ref());
        set(&frame, "resourceWidth", resource_width);
        set(&frame, "resourceHeight", resource_height);
        set(&frame, "format", format);
        // `view` is safe here because the callback is synchronous and the page copies the view
        // before it returns. A copy at this boundary would double the full-frame allocation.
        let pixel_view = unsafe { js_sys::Uint32Array::view(pixels) };
        let _ = js_sys::Reflect::set(&frame, &JsValue::from_str("pixels"), pixel_view.as_ref());
        // FrameSink cannot surface a JS exception. The controller owns the error/fallback policy;
        // ignoring an exception here keeps a guest presentation fault from aborting the emulator.
        let _ = self.callback.call1(&JsValue::NULL, &frame);
    }

    fn clear(&mut self) {
        let frame = js_sys::Object::new();
        let _ = js_sys::Reflect::set(
            &frame,
            &JsValue::from_str("type"),
            &JsValue::from_str("clear"),
        );
        let _ = self.callback.call1(&JsValue::NULL, &frame);
    }

    fn cursor_state(
        &mut self,
        state: wasm_vm_core::dev::virtio::gpu::CursorState,
        format: Option<u32>,
        resource_width: u32,
        resource_height: u32,
        pixels: &[u32],
    ) {
        self.emit_cursor(
            "cursor-update",
            state,
            format,
            resource_width,
            resource_height,
            pixels,
        );
    }

    fn cursor_move(&mut self, state: wasm_vm_core::dev::virtio::gpu::CursorState) {
        self.emit_cursor("cursor-move", state, None, 0, 0, &[]);
    }
}

#[cfg(all(target_arch = "wasm32", not(feature = "zicsr-stub")))]
#[wasm_bindgen]
impl WasmLinux {
    /// Select after restore, before execution; not a general Worker mutation RPC.
    #[wasm_bindgen(js_name = setColdCounterRecycling)]
    pub fn set_cold_counter_recycling(&self, enabled: bool) -> Result<bool, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        Ok(select_cold_counter_recycling(&mut inner.machine, enabled))
    }

    /// Arm after restore, before execution; not exposed as a general Worker mutation RPC.
    #[wasm_bindgen(js_name = setAdmissionProbe)]
    pub fn set_admission_probe(&self, enabled: bool) -> Result<bool, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.machine.set_admission_probe(enabled);
        Ok(enabled)
    }

    /// Assemble the platform and boot. `initrd` empty = none; `bootargs` empty = the default
    /// `console=ttyS0 earlycon=sbi`. `output(bytes: Uint8Array)` receives console output.
    #[wasm_bindgen(constructor)]
    pub fn new(
        ram_mib: u32,
        kernel: &[u8],
        initrd: &[u8],
        bootargs: String,
        output: js_sys::Function,
        enable_mic: bool,
    ) -> Result<WasmLinux, JsError> {
        let initrd_opt = if initrd.is_empty() {
            None
        } else {
            Some(initrd)
        };
        let args = if bootargs.is_empty() {
            "console=ttyS0 earlycon=sbi".to_string()
        } else {
            bootargs
        };
        Self::assemble(
            ram_mib,
            kernel,
            initrd_opt,
            DiskChoice::None,
            &args,
            output,
            enable_mic,
        )
    }

    /// E2-T26 capstone: boot from a virtio-blk DISK image (e.g. the Alpine ext4 rootfs) instead of
    /// an initramfs. `disk` is MOVED into an in-memory `BlockBackend` (one wasm-side copy — the T21
    /// single-copy discipline; a `&[u8]` + `.to_vec()` would double-allocate 512 MB). Default
    /// bootargs mount `/dev/vda` as root.
    #[wasm_bindgen(js_name = newDisk)]
    pub fn new_disk(
        ram_mib: u32,
        kernel: &[u8],
        disk: Vec<u8>,
        bootargs: String,
        output: js_sys::Function,
        enable_mic: bool,
    ) -> Result<WasmLinux, JsError> {
        let args = if bootargs.is_empty() {
            "root=/dev/vda rw console=ttyS0 earlycon=sbi".to_string()
        } else {
            bootargs
        };
        Self::assemble(
            ram_mib,
            kernel,
            None,
            DiskChoice::Mem(disk),
            &args,
            output,
            enable_mic,
        )
    }

    /// E3-T02: boot from a CHUNKED image fetched lazily over HTTP. Instead of a full disk `Vec`, take
    /// the image `manifest` JSON and the `base_url` its chunks live under (must end in `/`). A guest
    /// disk read of an absent chunk parks (deferred virtio-blk completion) until `fetchPending`
    /// retrieves and hash-verifies that chunk. No full-image download ever happens.
    #[wasm_bindgen(js_name = newChunkedDisk)]
    #[allow(clippy::too_many_arguments)]
    pub fn new_chunked_disk(
        ram_mib: u32,
        kernel: &[u8],
        manifest_json: &str,
        base_url: String,
        cache_budget_mib: u32,
        boot_profile: Vec<u32>,
        bootargs: String,
        output: js_sys::Function,
        enable_mic: bool,
    ) -> Result<WasmLinux, JsError> {
        let manifest = wasm_vm_storage::ImageManifest::from_json(manifest_json)
            .map_err(|e| JsError::new(&format!("bad image manifest: {e:?}")))?;
        let args = if bootargs.is_empty() {
            "root=/dev/vda rw console=ttyS0 earlycon=sbi".to_string()
        } else {
            bootargs
        };
        // E3-T03 cache budget: `cache_budget_mib` MiB (0 → 256 MiB default).
        let budget = if cache_budget_mib == 0 {
            256
        } else {
            cache_budget_mib
        } as u64
            * 1024
            * 1024;
        // The boot profile (a JSON array parsed JS-side) prefetches boot-critical chunks up front.
        let profile: Vec<usize> = boot_profile.into_iter().map(|c| c as usize).collect();
        Self::assemble(
            ram_mib,
            kernel,
            None,
            DiskChoice::Chunked {
                manifest,
                base_url,
                budget,
                profile,
            },
            &args,
            output,
            enable_mic,
        )
    }

    /// Pinned 256 MiB RV64 Linux software-session images. It installs owned block, network,
    /// agent, RTC and entropy boundaries before boot, and never creates a live transport while
    /// replaying. The caller supplies the immutable base chunks to the recording broker.
    #[wasm_bindgen(js_name = newExactSession)]
    pub fn new_exact_session(
        kernel: &[u8],
        manifest_json: &str,
        bootargs: String,
        output: js_sys::Function,
        replay: bool,
    ) -> Result<WasmLinux, JsError> {
        Self::new_software_session_mode(
            kernel,
            manifest_json,
            bootargs,
            output,
            if replay {
                wasm_vm_core::session_profile::ExecutionMode::Replay
            } else {
                wasm_vm_core::session_profile::ExecutionMode::Record
            },
        )
    }

    /// Same pinned software profile and owned providers, with all capture disabled.
    /// This live control cannot create, restore, export or masquerade as recorded history.
    #[wasm_bindgen(js_name = newUnrecordedSession)]
    pub fn new_unrecorded_session(
        kernel: &[u8],
        manifest_json: &str,
        bootargs: String,
        output: js_sys::Function,
    ) -> Result<WasmLinux, JsError> {
        Self::new_software_session_mode(
            kernel,
            manifest_json,
            bootargs,
            output,
            wasm_vm_core::session_profile::ExecutionMode::LiveUnrecorded,
        )
    }

    fn new_software_session_mode(
        kernel: &[u8],
        manifest_json: &str,
        bootargs: String,
        output: js_sys::Function,
        mode: wasm_vm_core::session_profile::ExecutionMode,
    ) -> Result<WasmLinux, JsError> {
        let manifest = wasm_vm_storage::ImageManifest::from_json(manifest_json)
            .map_err(|e| JsError::new(&format!("exact session manifest: {e:?}")))?;
        let pinned_base = browser_file_transfer::parse_sha256(
            "bf6a2c61eb5292f5d1901bced572c51db4f63a18a85bf673b5871bccc46c8c46",
        )
        .map_err(|_| JsError::new("exact session base pin"))?;
        let pinned_kernel = browser_file_transfer::parse_sha256(
            "af7c4e471ed4dabdbe5a2717d81cc034b511d2b0f7706de66ad9e84e078c7cce",
        )
        .map_err(|_| JsError::new("exact session kernel pin"))?;
        let file_example_base = browser_file_transfer::parse_sha256(
            "4540d8318e1033418d544d020c7011cd5871ccb3ac7e968dc9adae3859873f22",
        )
        .map_err(|_| JsError::new("exact session file example pin"))?;
        let alpine = manifest.base_hash() == pinned_base
            && manifest.image_len == 512 << 20
            && manifest.chunk_size == 128 << 10
            && bootargs == "root=/dev/vda rw console=ttyS0 earlycon=sbi init=/bin/sh -- +i";
        let file_example = manifest.base_hash() == file_example_base
            && manifest.image_len == 8 << 20
            && manifest.chunk_size == 256 << 10
            && bootargs == "root=/dev/vda rw console=ttyS0 earlycon=sbi init=/init";
        if Sha256::digest(kernel).as_slice() != pinned_kernel || !(alpine || file_example) {
            return Err(JsError::new("exact session software profile mismatch"));
        }
        Self::assemble(
            256,
            kernel,
            None,
            DiskChoice::ExactSession {
                manifest,
                mode,
                gpu: false,
            },
            &bootargs,
            output,
            false,
        )
    }

    /// Boot from a chunked base image plus a validated, in-memory `WVOD1` copy-on-write seed.
    /// The delta is bound to the manifest's base hash and image length, and its generation is
    /// stamped into the whole-machine resume coherence header. This constructor never opens or
    /// writes IndexedDB; `saveSnapshot` remains the raw in-memory resume surface while the
    /// persisted snapshot APIs stay `not_persistent`.
    #[wasm_bindgen(js_name = newChunkedDiskSeeded)]
    #[allow(clippy::too_many_arguments)]
    pub fn new_chunked_disk_seeded(
        ram_mib: u32,
        kernel: &[u8],
        manifest_json: &str,
        base_url: String,
        cache_budget_mib: u32,
        boot_profile: Vec<u32>,
        bootargs: String,
        output: js_sys::Function,
        enable_mic: bool,
        delta_bytes: Vec<u8>,
    ) -> Result<WasmLinux, JsError> {
        let manifest = wasm_vm_storage::ImageManifest::from_json(manifest_json)
            .map_err(|e| JsError::new(&format!("bad image manifest: {e:?}")))?;
        let delta = wasm_vm_storage::OverlayDelta::from_bytes(&delta_bytes)
            .map_err(|e| JsError::new(&format!("overlay delta parse: {e:?}")))?;
        let overlay = chunked::seeded_overlay(&manifest, &delta).map_err(|e| {
            let message = match e {
                chunked::SeededOverlayError::BaseMismatch
                | chunked::SeededOverlayError::ImageLengthMismatch => "delta_base_mismatch",
                chunked::SeededOverlayError::BlockOutOfBounds { .. } => "delta_block_out_of_bounds",
                chunked::SeededOverlayError::DuplicateBlock { .. } => "delta_duplicate_block",
            };
            JsError::new(message)
        })?;
        let args = if bootargs.is_empty() {
            "root=/dev/vda rw console=ttyS0 earlycon=sbi".to_string()
        } else {
            bootargs
        };
        let budget = if cache_budget_mib == 0 {
            256
        } else {
            cache_budget_mib
        } as u64
            * 1024
            * 1024;
        let profile: Vec<usize> = boot_profile.into_iter().map(|c| c as usize).collect();
        Self::assemble(
            ram_mib,
            kernel,
            None,
            DiskChoice::ChunkedSeeded {
                manifest,
                base_url,
                budget,
                profile,
                overlay,
                generation: delta.generation,
            },
            &args,
            output,
            enable_mic,
        )
    }

    /// E4-T28e: boot the normal lazy Alpine root disk with one additional read-only virtio-blk
    /// image. The extra image is passed by value so the fetched overlay becomes one resident Rust
    /// buffer; it is never compiled or transformed on the host. The first free slot after browser
    /// Linux's net/rng/keyboard/tablet/mouse reservation is used, leaving `/dev/vdb` as the second
    /// block device.
    #[wasm_bindgen(js_name = newChunkedDiskWithExtra)]
    #[allow(clippy::too_many_arguments)]
    pub fn new_chunked_disk_with_extra(
        ram_mib: u32,
        kernel: &[u8],
        manifest_json: &str,
        base_url: String,
        cache_budget_mib: u32,
        boot_profile: Vec<u32>,
        extra_disk: Vec<u8>,
        bootargs: String,
        output: js_sys::Function,
        enable_mic: bool,
    ) -> Result<WasmLinux, JsError> {
        let manifest = wasm_vm_storage::ImageManifest::from_json(manifest_json)
            .map_err(|e| JsError::new(&format!("bad image manifest: {e:?}")))?;
        let args = if bootargs.is_empty() {
            "root=/dev/vda rw console=ttyS0 earlycon=sbi".to_string()
        } else {
            bootargs
        };
        let budget = if cache_budget_mib == 0 {
            256
        } else {
            cache_budget_mib
        } as u64
            * 1024
            * 1024;
        let profile: Vec<usize> = boot_profile.into_iter().map(|c| c as usize).collect();
        Self::assemble(
            ram_mib,
            kernel,
            None,
            DiskChoice::ChunkedWithExtra {
                manifest,
                base_url,
                budget,
                profile,
                extra_disk,
            },
            &args,
            output,
            enable_mic,
        )
    }

    /// E3-T05: like [`Self::new_chunked_disk`], but the copy-on-write overlay is persisted to
    /// IndexedDB — guest writes survive a tab reload. Async: opens the image-namespaced DB (checking
    /// its recorded base binding against the manifest — a mismatch/older-version is a typed error, not
    /// silent reuse), loads any previously persisted blocks, and boots over them. Call `persistPending`
    /// to flush new writes durably (its Promise resolves on the IndexedDB transaction `complete`).
    #[wasm_bindgen(js_name = newChunkedDiskPersistent)]
    #[allow(clippy::too_many_arguments)]
    pub async fn new_chunked_disk_persistent(
        ram_mib: u32,
        kernel: Vec<u8>,
        manifest_json: String,
        base_url: String,
        cache_budget_mib: u32,
        boot_profile: Vec<u32>,
        bootargs: String,
        read_only: bool,
        output: js_sys::Function,
        seed_identity: Option<String>,
        enable_mic: bool,
    ) -> Result<WasmLinux, JsError> {
        let manifest = wasm_vm_storage::ImageManifest::from_json(&manifest_json)
            .map_err(|e| JsError::new(&format!("bad image manifest: {e:?}")))?;
        let base_binding = manifest.base_hash();

        // Open the durable store and reconcile its meta record with this base.
        let seed_identity = parse_overlay_seed_identity(seed_identity)?;
        let idb = idb_store::IdbStore::open(&base_binding, seed_identity.as_ref())
            .await
            .map_err(|e| JsError::new(&format!("IndexedDB open: {e:?}")))?;
        let overlay_generation = match idb
            .read_meta()
            .await
            .map_err(|e| JsError::new(&format!("IndexedDB read meta: {e:?}")))?
        {
            Some(bytes) => {
                let meta = wasm_vm_storage::OverlayMeta::from_bytes(&bytes)
                    .map_err(|e| JsError::new(&format!("overlay meta: {e:?}")))?;
                meta.check(&manifest)
                    .map_err(|e| JsError::new(&format!("overlay/base mismatch: {e:?}")))?;
                meta.generation
            }
            None => {
                // E3-T09: an RO tab must not write ANYTHING — not even the meta record of a
                // brand-new DB (that's the writer's job; an empty DB simply reads as no blocks).
                if !read_only {
                    idb.write_meta(&wasm_vm_storage::OverlayMeta::new(&manifest).to_bytes())
                        .await
                        .map_err(|e| JsError::new(&format!("IndexedDB write meta: {e:?}")))?;
                }
                0
            }
        };
        let loaded = idb
            .load_blocks()
            .await
            .map_err(|e| JsError::new(&format!("IndexedDB load: {e:?}")))?;

        let queue = std::rc::Rc::new(RefCell::new(wasm_vm_storage::PersistQueue::new()));
        let args = if bootargs.is_empty() {
            // E3-T09: an RO boot asks the kernel for an ro root up front — mounting rw on a
            // VIRTIO_BLK_F_RO device would fail. `norecovery`: the overlay snapshot an RO tab
            // loads may carry a dirty journal (the writer tab replays it in ITS memory only);
            // ext4 refuses a ro mount that needs recovery ("unable to mount root fs" panic —
            // seen in the first dual-boot run), and norecovery mounts it read-only anyway.
            // Caveat (documented): the RO view may be slightly stale w.r.t. unreplayed journal
            // entries — exactly the right trade for a browse-only tab.
            if read_only {
                "root=/dev/vda ro rootflags=norecovery console=ttyS0 earlycon=sbi".to_string()
            } else {
                "root=/dev/vda rw console=ttyS0 earlycon=sbi".to_string()
            }
        } else {
            bootargs
        };
        let budget = if cache_budget_mib == 0 {
            256
        } else {
            cache_budget_mib
        } as u64
            * 1024
            * 1024;
        let profile: Vec<usize> = boot_profile.into_iter().map(|c| c as usize).collect();
        Self::assemble(
            ram_mib,
            &kernel,
            None,
            DiskChoice::ChunkedPersistent {
                manifest,
                base_url,
                budget,
                profile,
                loaded,
                idb,
                queue,
                generation: overlay_generation,
                read_only,
            },
            &args,
            output,
            enable_mic,
        )
    }

    /// Shared platform assembly for the initramfs (`new`), in-memory disk (`newDisk`), and lazy
    /// chunked-disk (`newChunkedDisk`) boot paths.
    fn assemble(
        ram_mib: u32,
        kernel: &[u8],
        initrd: Option<&[u8]>,
        disk: DiskChoice,
        bootargs: &str,
        output: js_sys::Function,
        enable_mic: bool,
    ) -> Result<WasmLinux, JsError> {
        init_diagnostics();
        let bytes = (ram_mib as usize).saturating_mul(1024 * 1024);
        let mut machine = Machine::try_new(bytes)
            .map_err(|_| JsError::new(&format!("cannot allocate {ram_mib} MiB of guest RAM")))?;
        // E4-T40f: block discovery only feeds the JIT; `enableJit` turns it back on.
        machine.set_block_discovery(false);
        let owned_mode = match &disk {
            DiskChoice::ExactSession { mode, .. } => Some(*mode),
            _ => None,
        };
        let exact_replay = owned_mode
            .filter(|mode| mode.captures())
            .map(|mode| mode.replay());
        let exact_image_len = match &disk {
            DiskChoice::ExactSession { manifest, .. } => Some(manifest.image_len),
            _ => None,
        };
        let exact_gpu = matches!(&disk, DiskChoice::ExactSession { gpu: true, .. });
        let uart = if let DiskChoice::ExactSession {
            manifest,
            mode,
            gpu,
        } = &disk
        {
            use wasm_vm_core::session_devices::{BaseDisk, PayloadRef};
            let chunks = manifest
                .chunks
                .iter()
                .enumerate()
                .map(|(index, hash)| {
                    let sha256 = browser_file_transfer::parse_sha256(hash)
                        .map_err(|e| JsError::new(&format!("session base chunk: {e:?}")))?;
                    let length = (manifest.image_len
                        - index as u64 * u64::from(manifest.chunk_size))
                    .min(u64::from(manifest.chunk_size)) as u32;
                    Ok(PayloadRef { sha256, length })
                })
                .collect::<Result<Vec<_>, JsError>>()?;
            let base = BaseDisk {
                identity: manifest.base_hash(),
                sectors: manifest.image_len / 512,
                chunk_bytes: manifest.chunk_size,
                chunks,
            };
            #[cfg(feature = "virgl-renderer")]
            let installed = if *gpu {
                machine.install_full_gpu_mode(
                    base,
                    Box::new(JsWallClock),
                    Box::new(crypto_entropy::CryptoEntropy),
                    build_core_hash(),
                    *mode,
                )
            } else {
                machine.install_full_software_mode(
                    base,
                    Box::new(JsWallClock),
                    Box::new(crypto_entropy::CryptoEntropy),
                    build_core_hash(),
                    *mode,
                )
            };
            #[cfg(not(feature = "virgl-renderer"))]
            let installed = {
                if *gpu {
                    return Err(JsError::new("GPU session support is unavailable"));
                }
                machine.install_full_software_mode(
                    base,
                    Box::new(JsWallClock),
                    Box::new(crypto_entropy::CryptoEntropy),
                    build_core_hash(),
                    *mode,
                )
            };
            installed.map_err(|e| JsError::new(&format!("exact session profile: {e:?}")))?
        } else {
            // Ordinary live assemblies retain their established host transports and slot map.
            machine.enable_clint(10);
            machine.enable_plic();
            machine.enable_rtc(Box::new(JsWallClock));
            machine.enable_syscon();
            machine.enable_uart16550()
        };
        let mut fetch = None;
        let mut persist = None;
        let mut disk_ro: Option<std::rc::Rc<std::cell::Cell<bool>>> = None;
        let mut file_transfers = None;
        let mut checkpoint_disk: Option<Box<dyn chunked::DiskSnapshot>> = None;
        // E3-T12d: the base binding for the durable resume-snapshot store. Raw in-memory resume
        // wrappers use the separate `resume_base`; this remains None until a persistent namespace
        // (or an explicitly stamped boot-snapshot identity) is selected.
        let mut snapshot_base: Option<[u8; 32]> = None;
        let mut resume_base: Option<[u8; 32]> = None;
        let mut snapshot_read_only = false;
        match disk {
            DiskChoice::ExactSession { .. } => {}
            // Alpine over virtio-blk: the image is owned by an in-memory BlockBackend in slot 0.
            DiskChoice::Mem(image) => {
                machine.enable_virtio_blk(Box::new(wasm_vm_core::block::MemBackend::new(image)));
            }
            // Lazy chunked image: a ChunkedBackend over a bounded BlockCache the fetch layer fills.
            DiskChoice::Chunked {
                manifest,
                base_url,
                budget,
                profile,
            } => {
                let base_binding = manifest.base_hash();
                machine.set_snapshot_identity_with_generation(build_core_hash(), base_binding, 0);
                resume_base = Some(base_binding);
                let store =
                    std::rc::Rc::new(RefCell::new(wasm_vm_storage::BlockCache::new(budget)));
                // The fetch state comes first so the block backend can read a missing chunk
                // straight from a whole-image prefill (`setLocalImage`) instead of parking.
                let fetch_state = std::rc::Rc::new(http_fetch::FetchState::new(
                    manifest.clone(),
                    base_url,
                    store.clone(),
                    profile,
                ));
                let mut backend = chunked::ChunkedBackend::new(&manifest, store.clone());
                backend.set_local_reader(http_fetch::local_reader(&fetch_state));
                let backend = chunked::CheckpointDisk::new(backend);
                checkpoint_disk = Some(Box::new(backend.clone()));
                machine.enable_virtio_blk(Box::new(backend));
                fetch = Some(fetch_state);
            }
            DiskChoice::ChunkedSeeded {
                manifest,
                base_url,
                budget,
                profile,
                overlay,
                generation,
            } => {
                let base_binding = manifest.base_hash();
                machine.set_snapshot_identity_with_generation(
                    build_core_hash(),
                    base_binding,
                    generation,
                );
                resume_base = Some(base_binding);
                let store =
                    std::rc::Rc::new(RefCell::new(wasm_vm_storage::BlockCache::new(budget)));
                // The fetch state comes first so the block backend can read a missing chunk
                // straight from a whole-image prefill (`setLocalImage`) instead of parking.
                let fetch_state = std::rc::Rc::new(http_fetch::FetchState::new(
                    manifest.clone(),
                    base_url,
                    store.clone(),
                    profile,
                ));
                let mut backend =
                    chunked::ChunkedBackend::with_overlay(overlay, &manifest, store.clone())
                        .map_err(|e| JsError::new(&format!("overlay attach: {e:?}")))?;
                backend.set_local_reader(http_fetch::local_reader(&fetch_state));
                let backend = chunked::CheckpointDisk::new(backend);
                checkpoint_disk = Some(Box::new(backend.clone()));
                machine.enable_virtio_blk(Box::new(backend));
                fetch = Some(fetch_state);
            }
            DiskChoice::ChunkedWithExtra {
                manifest,
                base_url,
                budget,
                profile,
                extra_disk,
            } => {
                let store =
                    std::rc::Rc::new(RefCell::new(wasm_vm_storage::BlockCache::new(budget)));
                // The fetch state comes first so the block backend can read a missing chunk
                // straight from a whole-image prefill (`setLocalImage`) instead of parking.
                let fetch_state = std::rc::Rc::new(http_fetch::FetchState::new(
                    manifest.clone(),
                    base_url,
                    store.clone(),
                    profile,
                ));
                let mut backend = chunked::ChunkedBackend::new(&manifest, store.clone());
                backend.set_local_reader(http_fetch::local_reader(&fetch_state));
                machine.enable_virtio_blk(Box::new(backend));
                // Keep slots 1/2 available for net/rng, slot 3 for the keyboard, and slots 4/5 for
                // the tablet/mouse pair. Linux's block-major enumeration still names this second
                // block device `/dev/vdb`.
                machine.enable_virtio_blk_at(
                    wasm_vm_core::dev::virtio::input::pointer::FIRST_FREE_VIRTIO_SLOT,
                    Box::new(wasm_vm_core::block::MemBackend::new_read_only(extra_disk)),
                );
                fetch = Some(fetch_state);
            }
            // E3-T05 durable chunked image: the overlay is a WriteBackOverlay (reopened blocks +
            // shared persist queue) so guest writes survive a reload; base chunks still lazily fetched.
            DiskChoice::ChunkedPersistent {
                manifest,
                base_url,
                budget,
                profile,
                loaded,
                idb,
                queue,
                generation,
                read_only,
            } => {
                // E3-T12d: bind the resume snapshot to this base image + stamp the machine's coherence
                // header, so a snapshot taken here fails the guard if reloaded against a foreign build
                // or a foreign base image. `base_hash()` is the same binding the snapshot store is
                // namespaced by. Reconstruct the generation committed with the durable blocks so a
                // resume snapshot cannot silently ride over writes made before this boot.
                let base_binding = manifest.base_hash();
                machine.set_snapshot_identity_with_generation(
                    build_core_hash(),
                    base_binding,
                    generation,
                );
                resume_base = Some(base_binding);
                snapshot_base = Some(base_binding);
                snapshot_read_only = read_only;
                let store =
                    std::rc::Rc::new(RefCell::new(wasm_vm_storage::BlockCache::new(budget)));
                let overlay = wasm_vm_storage::WriteBackOverlay::with_shared_queue(
                    &manifest,
                    queue.clone(),
                    loaded,
                );
                let disk = wasm_vm_storage::OverlayDisk::attach(overlay, &manifest)
                    .map_err(|e| JsError::new(&format!("overlay attach: {e:?}")))?;
                let overlay_meta = wasm_vm_storage::OverlayMeta::new(&manifest);
                // The fetch state comes first so the block backend can read a missing chunk
                // straight from a whole-image prefill (`setLocalImage`) instead of parking.
                let fetch_state = std::rc::Rc::new(http_fetch::FetchState::new(
                    manifest.clone(),
                    base_url,
                    store.clone(),
                    profile,
                ));
                let mut backend =
                    chunked::ChunkedBackend::from_persistent_disk(disk, store.clone());
                backend.set_local_reader(http_fetch::local_reader(&fetch_state));
                if read_only {
                    // E3-T09: writes refused at this seam; the device advertises F_RO; and no
                    // persist pump exists (`persist` stays None), so an RO tab cannot touch
                    // the writer's IndexedDB store even by accident.
                    backend.set_read_only();
                }
                // E3-T10: keep the shared RO flag so `setDiskReadOnly` can flip it live after a
                // storage-quota hit (only meaningful for a writer boot).
                disk_ro = if read_only {
                    None
                } else {
                    Some(backend.read_only_flag())
                };
                let backend = chunked::CheckpointDisk::new(backend);
                checkpoint_disk = Some(Box::new(backend.clone()));
                machine.enable_virtio_blk(Box::new(backend));
                fetch = Some(fetch_state);
                if !read_only {
                    persist = Some((idb, queue, overlay_meta));
                }
            }
            // Busybox initramfs: the 8 empty virtio slots the DTB advertises.
            DiskChoice::None => {
                let _ = machine.enable_virtio_slots(None);
            }
        }
        // virtio-net in slot 1 on every boot shape — the guest sees eth0 (MAC 52:54:00:12:34:56).
        // Default: E3-T13 loopback (frames echo back). With `setSlirpNet(true)`, E3-net swaps in the
        // synchronous slirp LOCAL stack so the guest can DHCP a real IP (10.0.2.15) and reach the
        // gateway (10.0.2.2) — no tokio, no outbound yet (that's the WebSocket-relay slice).
        if owned_mode.is_some() {
            // The qualified core adapter was installed before boot. A replay cannot construct a
            // live provider; the page owns only immutable recording bytes.
        } else if slirp_net_enabled() {
            let start = js_sys::Date::now();
            let clock = Box::new(move || (js_sys::Date::now() - start) as i64);
            let (backend, dns): (_, Box<dyn wasm_vm_slirp::DnsService>) =
                if let Some((url, config)) = take_slirp_tailscale_worker() {
                    let transport =
                        worker_transport::BrowserWorkerTransport::connect(&url, &config)?;
                    let dns = Box::new(transport.dns_service());
                    let connector = wasm_vm_slirp::WsConnector::new(transport, Vec::new());
                    (
                        wasm_vm_slirp::SlirpLocalBackend::with_connector(
                            SLIRP_GATEWAY_MAC,
                            clock,
                            Box::new(connector),
                        ),
                        dns,
                    )
                } else if let Some(url) = slirp_relay_url() {
                    let transport = ws_transport::BrowserWebSocketTransport::connect(&url)?;
                    let connector =
                        wasm_vm_slirp::WsConnector::new(transport, take_slirp_relay_token());
                    (
                        wasm_vm_slirp::SlirpLocalBackend::with_connector(
                            SLIRP_GATEWAY_MAC,
                            clock,
                            Box::new(connector),
                        ),
                        Box::new(doh_fetch::BrowserDnsService::new(slirp_doh_endpoint())),
                    )
                } else {
                    (
                        wasm_vm_slirp::SlirpLocalBackend::new(SLIRP_GATEWAY_MAC, clock),
                        Box::new(doh_fetch::BrowserDnsService::new(slirp_doh_endpoint())),
                    )
                };
            let dhcp = wasm_vm_slirp::DhcpServer::new()
                .with_lease_secs(slirp_lease_secs())
                .with_mtu(slirp_mtu());
            set_slirp_dhcp_stats(dhcp.stats_handle());
            let backend = backend.with_dhcp_server(dhcp).with_dns_service(dns);
            let (transfers, shared) = browser_file_transfer::BrowserFileTransfers::new(backend);
            let _ = machine
                .enable_virtio_net(Box::new(browser_file_transfer::SharedSlirpBackend(shared)));
            file_transfers = Some(transfers);
        } else {
            let _ = machine.enable_virtio_net(Box::new(
                wasm_vm_core::dev::virtio::net::LoopbackBackend::new(),
            ));
        }
        // virtio-rng in slot 2 on every boot, backed by the browser CSPRNG
        // (`crypto.getRandomValues`). The guest binds it as `/dev/hwrng` and seeds its CRNG from
        // it, so `getrandom(2)`/`/dev/urandom` are ready early — without it the interpreted guest
        // scavenges entropy from interrupt jitter for many seconds, long enough that the first TLS
        // ClientHello's `RAND_bytes` stalls or fails (the E3-T19 guest-HTTPS flakiness).
        if owned_mode.is_none() {
            let _ = machine.enable_virtio_rng(Box::new(crypto_entropy::CryptoEntropy));
            // E5-T11c: attach the guest-visible keyboard on every browser boot. The host keymap can
            // inject make/break frames through WasmLinux::sendKeyboardEvent/syncKeyboard.
            let _ = machine.enable_virtio_keyboard();
            // A browser key transition is two bounded input events (EV_KEY + SYN_REPORT). Give the
            // interactive path the same finite burst headroom as the native display workload so a
            // terminal command cannot overflow the default generic-device budget and strand a key.
            if let Some(keyboard) = machine.keyboard_input() {
                keyboard.borrow_mut().set_pending_event_budget(
                    wasm_vm_core::dev::virtio::input::keyboard::INTERACTIVE_PENDING_EVENT_BUDGET,
                );
            }
            // E5-T14a: keep both pointer devices guest-visible on every browser boot. T14b selects
            // which state receives DOM frames; the tablet and relative mouse remain stable peers.
            let _ = machine.enable_virtio_pointer();
            // E5-T19d: expose the four-queue virtio-snd device after the established input slots. The
            // browser sink is intentionally NullSink until E5-T20's AudioWorklet bridge, but the
            // guest-facing controlq and real-time pacing already run through the production assembly.
            let audio_clock = JsHostTimer::new()
                .map(|clock| {
                    std::rc::Rc::new(clock)
                        as std::rc::Rc<dyn wasm_vm_core::dev::virtio::snd::AudioClock>
                })
                .unwrap_or_else(|| {
                    std::rc::Rc::new(wasm_vm_core::dev::virtio::snd::ManualAudioClock::new())
                        as std::rc::Rc<dyn wasm_vm_core::dev::virtio::snd::AudioClock>
                });
            let _ = machine.enable_virtio_snd_with_audio_and_capture(
                audio_clock,
                Box::new(wasm_vm_core::dev::virtio::snd::NullSink::new()),
                enable_mic,
            );
            // E5-T06d: preserve the established sound slot, then use the remaining optional
            // virtio-mmio slot for the browser display. A fully occupied legacy layout simply keeps
            // the GPU absent; attachDisplay reports that fact to the loader without replacing a
            // working device.
            let _ = machine.enable_virtio_gpu(Box::new(wasm_vm_core::dev::virtio::gpu::NullSink));
            // E5-T26f: the browser keeps all established devices and uses the ninth extension window
            // for the T23 named agent channel. Native callers retain the fixed slot-7 console helper.
            let _ = machine
                .enable_virtio_console_at(wasm_vm_core::platform::virt::VIRTIO_COUNT as usize - 1);
            machine.enable_builtin_sbi();
        }
        let out = std::rc::Rc::new(RefCell::new(Vec::new()));
        machine.sbi_set_console(Box::new(BufSink { buf: out.clone() }));
        machine
            .place_and_boot(kernel, initrd, bootargs)
            .map_err(|e| JsError::new(&format!("boot layout failed: {e:?}")))?;
        if exact_replay == Some(false) {
            machine
                .start_session_sources(machine.source_policy(), None)
                .map_err(|e| JsError::new(&format!("exact session sources: {e:?}")))?;
        }
        if exact_replay.is_some() {
            // T14's initial native checkpoint already includes every boot-loaded RAM byte.
            // Start T15's incremental epoch at that full base, not at the zeroed allocation:
            // otherwise the first one-instruction delta repeats the entire 24 MiB kernel.
            let ram = machine.bus_mut().ram_mut();
            ram.begin_dirty_epoch()
                .map_err(|_| JsError::new("exact session RAM epoch"))?;
            ram.finish_dirty_epoch(true)
                .map_err(|_| JsError::new("exact session RAM epoch"))?;
        }
        Ok(WasmLinux {
            #[cfg(feature = "virgl-renderer")]
            gpu_mailbox: RefCell::new(None),
            #[cfg(feature = "virgl-renderer")]
            gpu_session_stopped: std::rc::Rc::new(core::cell::Cell::new(false)),
            inner: std::rc::Rc::new(RefCell::new(LinuxInner {
                machine,
                session_kernel: Sha256::digest(kernel).into(),
                session_has_initrd: initrd.is_some(),
                session_has_mic: enable_mic,
                audio_attached: false,
                capture_attached: false,
                display_attached: false,
                uart,
                out,
                output,
                pending: std::collections::VecDeque::new(),
                input_capture: exact_replay.map(|replay| session_input::InputCapture {
                    replay,
                    paused: false,
                    stopped: false,
                }),
                unrecorded_input: owned_mode
                    .filter(|mode| !mode.captures())
                    .map(|_| Default::default()),
                exact_session: exact_replay,
                exact_image_len,
                exact_gpu,
                exact_driver: None,
                owned_http: None,
                finished: None,
                fetch,
                persist,
                disk_ro,
                file_transfers,
                checkpoint_disk,
                snapshot_base,
                resume_base,
                snapshot_read_only,
                snapshot_write_count: std::rc::Rc::new(std::cell::Cell::new(0)),
            })),
        })
    }

    /// E5-T20e: connect this assembled guest to the page-owned AudioWorklet ring and render clock.
    /// The buffers are validated against the T20a header before ownership crosses into the core;
    /// an invalid or missing sound device is a hard boot-configuration error rather than silent
    /// playback loss.
    #[wasm_bindgen(js_name = attachAudioOutput)]
    pub fn attach_audio_output(
        &self,
        shared_buffer: js_sys::SharedArrayBuffer,
        clock_buffer: js_sys::SharedArrayBuffer,
        capacity_frames: u32,
        sample_rate_hz: u32,
    ) -> Result<(), JsError> {
        let sink = SharedAudioSink::new(shared_buffer, capacity_frames, sample_rate_hz)?;
        let clock = SharedAudioClock::new(clock_buffer, sample_rate_hz)?;
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_unrecorded_mutation()?;
        inner.refuse_capture_mutation()?;
        if inner.machine.replace_virtio_snd_audio(
            std::rc::Rc::new(clock),
            Box::new(sink),
            sample_rate_hz,
        ) {
            inner.audio_attached = true;
            Ok(())
        } else {
            Err(JsError::new("virtio-snd is not assembled"))
        }
    }

    /// E5-T06d: attach the page-owned presentation callback after the machine has been assembled.
    /// The callback receives `{ scanout, rect, resourceWidth, resourceHeight, pixels }`, where
    /// `pixels` is a temporary `Uint32Array` view over wasm memory. The browser sink must copy it
    /// synchronously before returning so context-loss replay owns its latest frame.
    #[wasm_bindgen(js_name = attachDisplay)]
    pub fn attach_display(&self, callback: js_sys::Function) -> Result<bool, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        if inner
            .machine
            .replace_virtio_gpu_sink(Box::new(JsFrameSink { callback }))
        {
            inner.display_attached = true;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// E5-T06d: report whether a page presentation callback owns the assembled GPU sink.
    #[wasm_bindgen(js_name = displayReady)]
    pub fn display_ready(&self) -> Result<bool, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        Ok(inner.display_attached)
    }

    /// Request a preferred display mode. This does not resize a guest resource or claim the
    /// compositor has adopted the mode. Validate both JS values before borrowing/mutating state.
    #[wasm_bindgen(js_name = setDisplay)]
    pub fn set_display(&self, width: JsValue, height: JsValue) -> Result<bool, JsError> {
        let dimension = |value: JsValue| -> Result<u32, JsError> {
            let max = wasm_vm_core::dev::virtio::gpu::edid::MAX_EDID_DIMENSION;
            let number = value
                .as_f64()
                .ok_or_else(|| JsError::new("display dimension must be a number"))?;
            if !number.is_finite()
                || number.fract() != 0.0
                || number < 1.0
                || number > f64::from(max)
            {
                return Err(JsError::new(
                    "display dimension must be an integer in 1..=4095",
                ));
            }
            Ok(number as u32)
        };
        let (width, height) = (dimension(width)?, dimension(height)?);
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        if inner.input_capture.is_some() {
            let outcome = inner.capture_input(
                session_input::DISPLAY,
                &[width.to_le_bytes(), height.to_le_bytes()].concat(),
                false,
            )?;
            return Ok(outcome[0] == 0);
        }
        let Some((_, state)) = inner.machine.virtio_gpu() else {
            return Ok(false);
        };
        state
            .try_borrow_mut()
            .map_err(|_| reentrant())?
            .set_display(width, height);
        Ok(true)
    }

    /// E5-T26e: acknowledge a fresh application HELLO from the host T23d Channel. The console
    /// transport must already be open; a true result is the only value accepted by the browser
    /// restore bridge before it asks the core to publish a desktop snapshot.
    #[wasm_bindgen(js_name = confirmAgentHello)]
    pub fn confirm_agent_hello(&self) -> Result<bool, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        if inner.input_capture.is_some() {
            let outcome = inner.capture_input(session_input::HELLO, &[], false)?;
            return Ok(outcome[0] == 0);
        }
        Ok(inner.machine.confirm_virtio_console_agent_hello().is_some())
    }

    /// E5-T26f: take the live GPU/input/sound/agent component state at one bounded scheduler
    /// boundary. The core composes the existing codecs; this boundary only owns the JS byte copy.
    #[wasm_bindgen(js_name = saveDesktopSnapshot)]
    pub fn save_desktop_snapshot(&self) -> Result<JsValue, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_unrecorded_mutation()?;
        inner.refuse_capture_mutation()?;
        let blob = inner
            .machine
            .save_desktop_snapshot()
            .map_err(|error| JsError::new(&format!("desktop snapshot save {}", error.code())))?;
        Ok(js_sys::Uint8Array::from(&blob[..]).into())
    }

    /// E5-T26e: restore the versioned desktop envelope after the host Channel has completed its
    /// fresh HELLO intersection. The returned JSON-safe report is consumed by the T22 viewport
    /// owner; this call never silently attests success when the live console/device composition is
    /// unavailable.
    #[wasm_bindgen(js_name = restoreDesktopSnapshot)]
    pub fn restore_desktop_snapshot(
        &self,
        blob: Vec<u8>,
        host_width: u32,
        host_height: u32,
    ) -> Result<JsValue, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_unrecorded_mutation()?;
        inner.refuse_capture_mutation()?;
        let report = inner
            .machine
            .restore_desktop_snapshot(
                &blob,
                wasm_vm_core::desktop_restore::DisplaySize::new(host_width, host_height),
            )
            .map_err(|error| JsError::new(&format!("desktop restore {}", error.code())))?;
        let object = js_sys::Object::new();
        let set = |key: &str, value: JsValue| {
            let _ = js_sys::Reflect::set(&object, &JsValue::from_str(key), &value);
        };
        inner.owned_http = None;
        let size = |value: wasm_vm_core::desktop_restore::DisplaySize| {
            let pair = js_sys::Object::new();
            let _ = js_sys::Reflect::set(
                &pair,
                &JsValue::from_str("width"),
                &JsValue::from_f64(value.width as f64),
            );
            let _ = js_sys::Reflect::set(
                &pair,
                &JsValue::from_str("height"),
                &JsValue::from_f64(value.height as f64),
            );
            pair.into()
        };
        let disposition = match report.viewport {
            wasm_vm_core::desktop_restore::ViewportDisposition::Native => "native",
            wasm_vm_core::desktop_restore::ViewportDisposition::Letterbox => "letterbox",
        };
        set("boundaryId", JsValue::from_f64(report.boundary_id as f64));
        set("scanout", size(report.scanout));
        set("hostViewport", size(report.host_viewport));
        set("viewport", JsValue::from_str(disposition));
        set(
            "agentRehandshake",
            JsValue::from_bool(report.agent_rehandshake),
        );
        set(
            "inputReleaseEvents",
            JsValue::from_f64(report.input_release_events as f64),
        );
        set(
            "soundXrunEvents",
            JsValue::from_f64(report.sound_xrun_events as f64),
        );
        set(
            "fullRepairFrame",
            JsValue::from_bool(report.full_repair_frame),
        );
        Ok(object.into())
    }

    /// E5-T26f: enqueue one owned host-to-guest frame on the named virtio-console agent port.
    /// Returning the accepted byte count lets the page Channel fail closed on bounded
    /// backpressure instead of silently reporting that a frame was delivered.
    #[wasm_bindgen(js_name = sendAgentInput)]
    pub fn send_agent_input(&self, bytes: &[u8]) -> Result<u32, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        if inner.input_capture.is_some() {
            let outcome = inner.capture_input(session_input::AGENT, bytes, false)?;
            return Ok(outcome[1] as u32);
        }
        let state = inner
            .machine
            .virtio_console()
            .ok_or_else(|| JsError::new("virtio-console agent is not assembled"))?;
        let accepted = state.borrow_mut().enqueue_agent_input(bytes);
        u32::try_from(accepted).map_err(|_| JsError::new("agent input length exceeds u32"))
    }

    /// E5-T26f: drain complete guest-to-host agent frames after a run slice. The returned copy is
    /// transferred through the worker protocol and then decoded by the page-owned T23d Channel.
    #[wasm_bindgen(js_name = takeAgentOutput)]
    pub fn take_agent_output(&self) -> Result<js_sys::Uint8Array, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        let Some(state) = inner.machine.virtio_console() else {
            return Ok(js_sys::Uint8Array::new_with_length(0));
        };
        let bytes = state.borrow_mut().take_agent_output();
        Ok(js_sys::Uint8Array::from(bytes.as_slice()))
    }

    /// Inspect actual GPU state. Advertised dimensions and bound resource dimensions are
    /// deliberately separate: only guest SET_SCANOUT can change the latter. EDID is a copy.
    #[wasm_bindgen(js_name = displayStats)]
    pub fn display_stats(&self) -> Result<JsValue, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        let Some((_, state)) = inner.machine.virtio_gpu() else {
            return Ok(JsValue::NULL);
        };
        let state = state.try_borrow().map_err(|_| reentrant())?;
        let result = js_sys::Object::new();
        let set = |key: &str, value: JsValue| -> Result<(), JsError> {
            js_sys::Reflect::set(&result, &key.into(), &value)
                .map(|_| ())
                .map_err(|_| JsError::new("display stats property failed"))
        };
        let (width, height) = state.display_size();
        set("advertisedWidth", width.into())?;
        set("advertisedHeight", height.into())?;
        set("refreshHz", state.display_refresh_hz().into())?;
        set("pendingEvents", state.pending_events().into())?;
        set(
            "edid",
            js_sys::Uint8Array::from(state.edid().as_slice()).into(),
        )?;
        set("resourceCount", (state.resources.len() as f64).into())?;
        set(
            "resourceBytes",
            (state.resources.accounted_bytes() as f64).into(),
        )?;
        let scanout = state
            .scanout_resource
            .and_then(|id| state.resources.get(id).map(|r| (id, r)));
        set(
            "scanoutResource",
            scanout.map_or(JsValue::NULL, |(id, _)| id.into()),
        )?;
        set(
            "scanoutWidth",
            scanout.map_or(JsValue::NULL, |(_, r)| r.width.into()),
        )?;
        set(
            "scanoutHeight",
            scanout.map_or(JsValue::NULL, |(_, r)| r.height.into()),
        )?;
        Ok(result.into())
    }

    /// E5-T20e: report whether this guest owns the page-provided ring sink. Kept separate from
    /// `AudioWorkletSink.stats()` so a browser proof can distinguish an attached guest bridge from
    /// a standalone synthetic ring producer.
    #[wasm_bindgen(js_name = audioOutputReady)]
    pub fn audio_output_ready(&self) -> Result<bool, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        Ok(inner.audio_attached)
    }

    /// E5-T21d: attach the page-owned microphone ring as the guest's capture source. The ring is
    /// allocated before boot but contains no host media handle; permission remains lazy until the
    /// guest emits its first successful capture PCM_START edge.
    #[wasm_bindgen(js_name = attachAudioCapture)]
    pub fn attach_audio_capture(
        &self,
        shared_buffer: js_sys::SharedArrayBuffer,
        capacity_frames: u32,
        sample_rate_hz: u32,
    ) -> Result<(), JsError> {
        let source = SharedAudioCapture::new(shared_buffer, capacity_frames, sample_rate_hz)?;
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_unrecorded_mutation()?;
        inner.refuse_capture_mutation()?;
        if inner.machine.replace_virtio_snd_capture(Box::new(source)) {
            inner.capture_attached = true;
            Ok(())
        } else {
            Err(JsError::new("virtio-snd capture is not assembled"))
        }
    }

    /// E5-T21d: report whether this guest owns the page-provided capture ring.
    #[wasm_bindgen(js_name = audioCaptureReady)]
    pub fn audio_capture_ready(&self) -> Result<bool, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        Ok(inner.capture_attached)
    }

    /// E5-T21d: expose the input PCM lifecycle edge to the page. `startCount` increments only for
    /// successful guest PCM_START requests; the page uses it to make getUserMedia lazy and to
    /// re-request after a later guest retry without polling host media state speculatively.
    #[wasm_bindgen(js_name = virtioSndCaptureState)]
    pub fn virtio_snd_capture_state(&self) -> Result<JsValue, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        let Some((_, state)) = inner.machine.virtio_snd() else {
            return Ok(JsValue::NULL);
        };
        let state = state.borrow();
        let state_name = match state.capture_stream_state() {
            wasm_vm_core::dev::virtio::snd::PcmState::Released => "released",
            wasm_vm_core::dev::virtio::snd::PcmState::SetParams => "set-params",
            wasm_vm_core::dev::virtio::snd::PcmState::Prepared => "prepared",
            wasm_vm_core::dev::virtio::snd::PcmState::Running => "running",
            wasm_vm_core::dev::virtio::snd::PcmState::Stopped => "stopped",
        };
        let snapshot = js_sys::Object::new();
        let set = |key: &str, value: &JsValue| {
            let _ = js_sys::Reflect::set(&snapshot, &JsValue::from_str(key), value);
        };
        set("enabled", &JsValue::from_bool(state.capture_enabled()));
        set("state", &JsValue::from_str(state_name));
        set(
            "startCount",
            &JsValue::from_f64(state.capture_start_count() as f64),
        );
        set(
            "lifecycleEpoch",
            &JsValue::from_f64(state.capture_lifecycle_epoch() as f64),
        );
        set(
            "pendingBuffers",
            &JsValue::from_f64(state.capture_pending_count() as f64),
        );
        set(
            "pendingEvents",
            &JsValue::from_f64(state.pending_event_count() as f64),
        );
        set(
            "captureAttached",
            &JsValue::from_bool(inner.capture_attached),
        );
        Ok(snapshot.into())
    }

    /// E5-T21d: turn a host capture lifecycle failure into the existing bounded virtio-snd input
    /// XRUN event. The event is delivered through the guest's eventq at the next run boundary;
    /// PCM rxq buffers continue to complete with zero-filled, clock-paced data.
    #[wasm_bindgen(js_name = notifyCaptureEvent)]
    pub fn notify_capture_event(&self, event: String) -> Result<bool, JsError> {
        if !matches!(event.as_str(), "denied" | "revoked" | "muted") {
            return Err(JsError::new("unsupported capture lifecycle event"));
        }
        let inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        let Some((_, state)) = inner.machine.virtio_snd() else {
            return Ok(false);
        };
        let mut state = state.borrow_mut();
        if !state.capture_enabled() {
            return Ok(false);
        }
        state.notify_capture_xrun();
        Ok(true)
    }

    /// E5-T21b: expose the assembled sound configuration for browser diagnostics. This is a
    /// read-only construction proof; the input stream metadata comes from the same core state that
    /// answers guest PCM_INFO, and no host capture handle is created by reading it.
    #[wasm_bindgen(js_name = virtioSndConfig)]
    pub fn virtio_snd_config(&self) -> Result<JsValue, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        let Some((slot, state)) = inner.machine.virtio_snd() else {
            return Err(JsError::new("virtio-snd is not assembled"));
        };
        let state = state.borrow();
        let config = js_sys::Object::new();
        let set = |key: &str, value: &JsValue| {
            let _ = js_sys::Reflect::set(&config, &JsValue::from_str(key), value);
        };
        set("slot", &JsValue::from_f64(slot as f64));
        set(
            "captureEnabled",
            &JsValue::from_bool(state.capture_enabled()),
        );
        set(
            "streamCount",
            &JsValue::from_f64(state.pcm_stream_count() as f64),
        );
        if state.capture_enabled() {
            let input = js_sys::Object::new();
            let set_input = |key: &str, value: &JsValue| {
                let _ = js_sys::Reflect::set(&input, &JsValue::from_str(key), value);
            };
            let info = wasm_vm_core::dev::virtio::snd::PcmInfo::input();
            set_input("direction", &JsValue::from_f64(info.direction as f64));
            set_input("formats", &JsValue::from_f64(info.formats as f64));
            set_input("rates", &JsValue::from_f64(info.rates as f64));
            set_input("channelsMin", &JsValue::from_f64(info.channels_min as f64));
            set_input("channelsMax", &JsValue::from_f64(info.channels_max as f64));
            set("input", &input.into());
        } else {
            set("input", &JsValue::NULL);
        }
        Ok(config.into())
    }

    /// E5-T26i: opt in to realm-monotonic guest time, or retain the deterministic ICount oracle.
    /// Unsupported labels and unavailable performance sources refuse before any clock mutation.
    #[wasm_bindgen(js_name = setGuestClock)]
    pub fn set_guest_clock(&self, mode: &str) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_unrecorded_mutation()?;
        inner.refuse_capture_mutation()?;
        select_guest_clock(&mut inner.machine, mode, || {
            JsHostTimer::new()
                .map(|clock| Box::new(clock) as Box<dyn wasm_vm_core::time::MonotonicClock>)
        })
        .map_err(JsError::new)
    }

    /// Explicit deterministic retirements-per-tick selection; never silently coerce JS input.
    #[wasm_bindgen(js_name = setICountDivider)]
    pub fn set_icount_divider(&self, value: JsValue) -> Result<(), JsError> {
        let divider = value
            .as_f64()
            .filter(|v| v.is_finite() && v.fract() == 0.0 && (1.0..=1024.0).contains(v))
            .ok_or_else(|| JsError::new("ICount divider must be an integer from 1 to 1024"))?;
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_unrecorded_mutation()?;
        inner.refuse_capture_mutation()?;
        inner
            .machine
            .set_icount_divider(divider as u64)
            .map_err(JsError::new)
    }

    /// Explicit loader pause/resume only. Background gaps keep the core catch-up policy.
    /// E5-T37b: host policy for an idle guest under the paced ICount clock (see
    /// `Machine::set_paced_idle_policy`). `yield_to_host` must be a boolean; `max_busy_lag_ms`
    /// is `undefined`/`null` (unbounded) or a finite number of milliseconds from 0 to one hour.
    /// Anything else is refused before the machine is touched. Inert in other clock modes.
    #[wasm_bindgen(js_name = setPacedIdlePolicy)]
    pub fn set_paced_idle_policy(
        &self,
        yield_to_host: JsValue,
        max_busy_lag_ms: JsValue,
    ) -> Result<(), JsError> {
        let yield_to_host = yield_to_host
            .as_bool()
            .ok_or_else(|| JsError::new("paced idle yield must be a boolean"))?;
        let lag = if max_busy_lag_ms.is_undefined() || max_busy_lag_ms.is_null() {
            None
        } else {
            let ms = max_busy_lag_ms
                .as_f64()
                .filter(|v| v.is_finite() && (0.0..=3_600_000.0).contains(v))
                .ok_or_else(|| {
                    JsError::new(
                        "paced idle busy lag must be a number of milliseconds, 0 to 3600000",
                    )
                })?;
            Some((ms * 1_000_000.0) as u64)
        };
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_unrecorded_mutation()?;
        inner.refuse_capture_mutation()?;
        inner.machine.set_paced_idle_policy(yield_to_host, lag);
        Ok(())
    }

    /// E5-T37b: milliseconds of host time until the timer the guest went idle waiting for, if
    /// the last `runChunk` ended at such a `wfi`; 0 otherwise. Reading it clears it.
    #[wasm_bindgen(js_name = takeIdleWaitMs)]
    pub fn take_idle_wait_ms(&self) -> Result<f64, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        Ok(inner
            .machine
            .take_idle_wait_nanos()
            .map_or(0.0, |ns| ns as f64 / 1_000_000.0))
    }

    #[wasm_bindgen(js_name = rebaseGuestClock)]
    pub fn rebase_guest_clock(&self) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_unrecorded_mutation()?;
        inner.machine.rebase_guest_clock();
        Ok(())
    }

    /// Read-only state: does not sample the clock or consume jump notifications. mtime is a decimal
    /// string so worker structured cloning cannot round a guest u64 through JavaScript Number.
    #[wasm_bindgen(js_name = guestClockState)]
    pub fn guest_clock_state(&self) -> Result<JsValue, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        let object = js_sys::Object::new();
        let set = |key: &str, value: JsValue| {
            let _ = js_sys::Reflect::set(&object, &JsValue::from_str(key), &value);
        };
        let mode = match inner.machine.guest_clock_mode() {
            wasm_vm_core::time::TimeMode::ICount => "icount",
            wasm_vm_core::time::TimeMode::PacedICount => "paced-icount",
            wasm_vm_core::time::TimeMode::WallClock => "wall",
        };
        set("mode", JsValue::from_str(mode));
        set(
            "mtime",
            JsValue::from_str(&inner.machine.clint_mtime().to_string()),
        );
        set(
            "timebaseHz",
            JsValue::from_f64(wasm_vm_core::platform::virt::TIMEBASE_FREQ_HZ as f64),
        );
        set(
            "clockDiv",
            JsValue::from_f64(inner.machine.guest_clock_div() as f64),
        );
        Ok(object.into())
    }

    /// E5-T26k: select one bounded decoded-cache capacity, without coercing JavaScript values.
    /// E4-T40d: 262144 joins the list for the Replay desktop (see the core setter).
    #[wasm_bindgen(js_name = setDecodedCacheEntries)]
    pub fn set_decoded_cache_entries(&self, value: JsValue) -> Result<(), JsError> {
        let entries = value
            .as_f64()
            .filter(|v| {
                wasm_vm_core::DECODED_CACHE_SIZES
                    .iter()
                    .any(|size| *v == *size as f64)
            })
            .ok_or_else(|| {
                JsError::new("decoded cache entries must be numeric 4096, 16384 or 262144")
            })?;
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner
            .machine
            .set_decoded_cache_entries(entries as usize)
            .map_err(JsError::new)
    }

    /// E4-T30: select the production interpreter fast path for a browser Linux guest. It combines
    /// physical-entry predecode reuse with the proven <=128-retire interrupt/device batching. The
    /// caller can turn it off for a byte-identical legacy A/B; enabling JIT later turns it back on
    /// because the compiled tier consumes the same block-discovery front end.
    #[wasm_bindgen(js_name = setFastInterpreter)]
    pub fn set_fast_interpreter(&self, on: bool) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.machine.set_block_cache(on);
        inner.machine.set_interrupt_batching(on);
        Ok(())
    }

    /// A/B switch for the turbo run loop, which is on by default and engages whenever the fast
    /// interpreter runs without the JIT. Guest-visible results are identical either way.
    #[wasm_bindgen(js_name = setTurbo)]
    pub fn set_turbo(&self, on: bool) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.machine.set_turbo(on);
        Ok(())
    }

    /// E4-T40c4: run the turbo loop's compiled tier (page units) on THIS Linux guest, compiling a
    /// physical code page after `threshold` block entries into it. Guest-visible results are
    /// identical with and without it.
    #[wasm_bindgen(js_name = enablePageUnits)]
    pub fn enable_page_units(&self, threshold: u32) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        let host = page_units::BrowserPageUnits::new()
            .map_err(|e| JsError::new(&format!("page units unavailable: {e:?}")))?;
        if inner.machine.turbo_layout(0).is_none() {
            return Err(JsError::new(
                "page units: the machine is not addressable by units",
            ));
        }
        inner
            .machine
            .set_page_unit_host(Some(Box::new(host)), threshold, 0);
        Ok(())
    }

    /// E4-T40c4: the compiled tier's counters, or `null` while it is off.
    #[wasm_bindgen(js_name = pageUnitStats)]
    pub fn page_unit_stats(&self) -> Result<JsValue, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        let Some(s) = inner.machine.page_unit_stats() else {
            return Ok(JsValue::NULL);
        };
        let obj = js_sys::Object::new();
        for (key, value) in [
            ("compiled", s.compiled),
            ("declined", s.declined),
            ("invalidated", s.invalidated),
            ("calls", s.calls),
            ("retired", s.retired),
            ("exitBoundary", s.exit_boundary),
            ("exitBail", s.exit_bail),
            ("exitCodeWrite", s.exit_code_write),
            ("empty", s.empty),
            ("chains", s.chains),
            ("resets", s.resets),
        ] {
            let _ = js_sys::Reflect::set(
                &obj,
                &JsValue::from_str(key),
                &JsValue::from_f64(value as f64),
            );
        }
        let _ = js_sys::Reflect::set(
            &obj,
            &JsValue::from_str("compileMs"),
            &JsValue::from_f64(page_units::COMPILE_MS.with(|c| c.get())),
        );
        Ok(obj.into())
    }

    /// E4-T29 Phase 2 (browser Linux path): attach the in-wasm JIT executor to THIS Linux guest and
    /// arm tier-up. The accelerated interpreter remains the fallback for cold/untranslatable blocks;
    /// the caller gates this on `crossOriginIsolated`.
    #[wasm_bindgen(js_name = enableJit)]
    pub fn enable_jit(&self, threshold: u32) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        enable_browser_jit(&mut inner.machine, threshold, JIT_RESIDENCY_REPACK_OFF)
    }

    /// E4-T38: enable the Linux browser JIT under one explicit residency policy. See
    /// [`WasmMachine::enable_jit_with_policy`] for the policy labels and cap semantics.
    #[wasm_bindgen(js_name = enableJitWithPolicy)]
    pub fn enable_jit_with_policy(
        &self,
        threshold: u32,
        residency_policy: String,
    ) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        enable_browser_jit(&mut inner.machine, threshold, &residency_policy)
    }

    /// E4-T39: toggle static region chaining without rebuilding the generated modules.
    #[wasm_bindgen(js_name = setChaining)]
    pub fn set_chaining(&self, on: bool) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.machine.set_chaining(on);
        Ok(())
    }

    /// E4-T39: toggle generated dynamic-return (`jalr`) chaining independently of static regions.
    #[wasm_bindgen(js_name = setDynamicChaining)]
    pub fn set_dynamic_chaining(&self, on: bool) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.machine.set_dynamic_chaining(on);
        Ok(())
    }

    /// E4-T29: the "JIT actually ran" proof for the browser Linux guest. Returns
    /// `{hasExecutor, compiledBlocks, executedBlocks, retiredViaJit}` read straight from the installed
    /// executor — `executedBlocks > 0` is the definitive evidence translated code executed (not merely
    /// that `enableJit` was called). `hasExecutor:false` means no JIT is attached at all.
    #[wasm_bindgen(js_name = jitStats)]
    pub fn jit_stats(&self) -> Result<JsValue, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        Ok(jit_stats_object(&inner.machine))
    }

    /// Actual work and capture-state diagnostics for the explicit OFF control only.
    #[wasm_bindgen(js_name = unrecordedControlState)]
    pub fn unrecorded_control_state(&self) -> Result<JsValue, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        let machine = &inner.machine;
        let work = machine
            .live_unrecorded_work()
            .ok_or_else(|| JsError::new("unrecorded control required"))?;
        let input = inner
            .unrecorded_input
            .ok_or_else(|| JsError::new("unrecorded input accounting missing"))?;
        #[cfg(feature = "virgl-renderer")]
        let gpu_result_capture = machine.session_gpu_cursor().is_ok();
        #[cfg(not(feature = "virgl-renderer"))]
        let gpu_result_capture = false;
        js_sys::JSON::parse(&serde_json::json!({
            "version":1,"mode":"live-unrecorded","ramBytes":machine.ram_len().to_string(),
            "divider":machine.guest_clock_div().to_string(),"gpu":inner.exact_gpu,
            "transition":work.transitions.to_string(),"retired":work.retired.to_string(),"idleTransitions":work.idle_transitions.to_string(),
            "sessionClock":machine.session_position().is_some(),"sourceCapture":machine.session_sources_active(),
            "pendingEvents":machine.session_pending_events(),"inputCapture":inner.input_capture.is_some(),
            "durableRecording":inner.persist.is_some() || inner.snapshot_base.is_some(),
            "legacyResumeIdentity":inner.resume_base.is_some(),"legacySnapshotNamespace":inner.snapshot_base.is_some(),
            "audioOutputAttached":inner.audio_attached,"audioCaptureAttached":inner.capture_attached,
            "recorderDirtyTracking":machine.recorder_dirty_tracking(),
            "pendingRamEpoch":machine.ram_epoch_pending(),"gpuResultCapture":gpu_result_capture,
            "uart":{"scope":"host offers and actual FIFO feeds; no payload history","offeredFrames":input.offered_frames.to_string(),
                "offeredBytes":input.offered_bytes.to_string(),"appliedBytes":input.applied_bytes.to_string(),
                "lastOfferTransition":input.last_offer_transition.to_string(),"lastFeedTransition":input.last_feed_transition.to_string(),
                "pendingBytes":inner.pending.len()}
        }).to_string()).map_err(|_| JsError::new("unrecorded diagnostics"))
    }

    /// Run up to `max_instrs`, drain console output to the JS callback, feed queued input to the
    /// 16550 RX, and return `{ done: bool, state: string|null, retired: number }`. A persistent caller may pass
    /// `persist_max_dirty_bytes`; execution then yields as soon as the write-back queue reaches
    /// that limit so JS can durably drain it before the guest can race arbitrarily far ahead.
    /// `state` is `"poweroff"`, `"reboot"`, `"fail:<code>"`, `"exited:<code>"`, or
    /// `"trap:<cause>"` once terminal.
    #[wasm_bindgen(js_name = runChunk)]
    pub fn run_chunk(
        &self,
        max_instrs: u32,
        persist_max_dirty_bytes: Option<u32>,
    ) -> Result<JsValue, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        if inner.machine.ram_epoch_pending() {
            return Err(JsError::new("session keyframe publication pending"));
        }
        if let Some(capture) = &inner.input_capture {
            if capture.replay {
                return Err(JsError::new(
                    "full replay runner is not admitted by input-only prefixes",
                ));
            }
            if capture.paused || capture.stopped {
                return Err(JsError::new("input prefix is paused or stopped"));
            }
        }
        let mut session_error = None;
        let mut recorded_console = Vec::new();
        let retired_before = inner.machine.irq_stats().retired;
        if inner.finished.is_none() {
            // Interleave RX refills with execution. The 16550 RX FIFO is 16 bytes; feeding it only
            // once per budget caps host→guest throughput at ~16 bytes per chunk and wastes the rest
            // of the budget on a near-empty FIFO. Instead, when input is queued, run in short slices
            // and top up the FIFO between them so the guest drains it many times within one budget
            // (bulk paste / held-key autorepeat throughput ~ slices × FIFO depth). When nothing is
            // queued this collapses to a single full-budget run — unless persistent-disk pressure
            // also needs a boundary. Without that boundary one 2M-instruction slice can complete an
            // 80 MiB `dd` before IndexedDB reports quota exhaustion, falsely returning success to
            // the guest before the UI can pause it (E3-T10 acceptance finding).
            const INPUT_SLICE: u64 = 16_384;
            const PERSIST_SLICE: u64 = 16_384;
            let mut remaining = max_instrs as u64;
            // All internal UART/persistence sub-runs are one JS-visible cooperative Worker slice.
            // Share one browser-executor submission budget across them; otherwise each 16,384-op
            // refill boundary would reset the budget and one runChunk could still compile hundreds
            // of blocks synchronously before input/RPC tasks regain the event loop.
            inner.machine.begin_cooperative_run();
            let outcome = loop {
                // Feed queued host input into the RX FIFO, up to its free space (no overrun).
                if !inner.pending.is_empty() {
                    let free = inner.uart.borrow().rx_free();
                    let n = free.min(inner.pending.len());
                    if n > 0 {
                        if inner.input_capture.is_some() {
                            let batch: Vec<u8> = inner.pending.iter().take(n).copied().collect();
                            let outcome =
                                inner.capture_input(session_input::UART_FEED, &batch, false)?;
                            if outcome[0] != 0 {
                                return Err(JsError::new("UART delivery refused before execution"));
                            }
                        } else {
                            let at = inner
                                .machine
                                .live_unrecorded_work()
                                .map_or(0, |work| work.transitions);
                            let input = inner
                                .unrecorded_input
                                .map(|progress| progress.fed(n as u64, at))
                                .transpose()
                                .map_err(JsError::new)?;
                            let batch: Vec<u8> = inner.pending.drain(..n).collect();
                            inner.uart.borrow_mut().push_input(&batch);
                            inner.unrecorded_input = input;
                        }
                    }
                }
                let persistence_bounded =
                    persist_max_dirty_bytes.is_some() && inner.persist.is_some();
                let step = if !inner.pending.is_empty() {
                    INPUT_SLICE.min(remaining)
                } else if persistence_bounded {
                    PERSIST_SLICE.min(remaining)
                } else {
                    remaining
                };
                let oc = inner.machine.run(step);
                remaining -= step;
                let persistence_due = persistence_bounded
                    && (inner.machine.blk_write_waiting()
                        || persist_max_dirty_bytes.is_some_and(|limit| {
                            limit > 0
                                && inner.persist.as_ref().is_some_and(|(_, queue, _)| {
                                    queue
                                        .borrow()
                                        .unpersisted_count()
                                        .saturating_mul(wasm_vm_storage::OVERLAY_BLOCK)
                                        >= limit as usize
                                })
                        }));
                if remaining == 0
                    || persistence_due
                    || inner.machine.session_sources_need_flush()
                    || !matches!(oc, RunOutcome::MaxInstrs)
                {
                    break oc;
                }
            };
            inner.machine.end_cooperative_run(outcome);
            if inner.exact_session == Some(false) && matches!(outcome, RunOutcome::MaxInstrs) {
                // The TX queue is part of the native UART snapshot. A browser scheduling change
                // must not decide when it is cleared: record the exact output bytes and apply the
                // drain through the same owned before-boundary as every other host effect.
                let mut expected = (*inner.out.borrow()).clone();
                expected.extend_from_slice(inner.uart.borrow().pending_output());
                if !expected.is_empty() {
                    if expected.len() > wasm_vm_core::session_clock::MAX_PAYLOAD {
                        return Err(JsError::new("exact console output exceeds event limit"));
                    }
                    let transition = inner.machine.session_position().unwrap().transition;
                    inner
                        .machine
                        .stage_session_effect(
                            transition,
                            wasm_vm_core::session_clock::SessionEffect::HostInput {
                                channel: wasm_vm_core::session_replay::OUTPUT_DRAIN_CHANNEL,
                                bytes: expected,
                            },
                        )
                        .map_err(|e| JsError::new(&format!("exact console reserve: {e:?}")))?;
                    let uart = inner.uart.clone();
                    let out = inner.out.clone();
                    let mut matched = false;
                    inner
                        .machine
                        .deliver_session_host_boundary(|_, channel, bytes| {
                            if channel != wasm_vm_core::session_replay::OUTPUT_DRAIN_CHANNEL {
                                return [1, 0, 0, 0];
                            }
                            recorded_console = std::mem::take(&mut *out.borrow_mut());
                            recorded_console.extend_from_slice(&uart.borrow_mut().take_output());
                            matched = recorded_console == bytes;
                            [u64::from(!matched), recorded_console.len() as u64, 0, 0]
                        })
                        .map_err(|e| JsError::new(&format!("exact console drain: {e:?}")))?;
                    if !matched {
                        return Err(JsError::new("exact console drain mismatch"));
                    }
                }
            } else {
                // The legacy live path has no event clock; preserve its existing console flow.
                let uart_out = inner.uart.borrow_mut().take_output();
                inner.out.borrow_mut().extend_from_slice(&uart_out);
            }
            inner.finished = match outcome {
                RunOutcome::Reset(wasm_vm_core::ExitReason::PowerOff) => Some("poweroff".into()),
                RunOutcome::Reset(wasm_vm_core::ExitReason::Reboot) => Some("reboot".into()),
                RunOutcome::Reset(wasm_vm_core::ExitReason::Fail(c)) => Some(format!("fail:{c}")),
                RunOutcome::Exited(code) => Some(format!("exited:{code}")),
                RunOutcome::Trapped(t) => Some(format!("trap:{:?}", t.cause)),
                RunOutcome::MaxInstrs => None, // keep going
                RunOutcome::SessionStopped(error) => {
                    session_error = Some(error);
                    Some(format!("session_clock:{error:?}"))
                }
            };
        }
        // Flush accumulated console output to JS as one chunk.
        let bytes = if inner.exact_session == Some(false) {
            recorded_console
        } else {
            std::mem::take(&mut *inner.out.borrow_mut())
        };
        if !bytes.is_empty() {
            let arr = js_sys::Uint8Array::from(&bytes[..]);
            let _ = inner.output.call1(&JsValue::NULL, &arr);
        }
        let obj = js_sys::Object::new();
        if let Some(error) = session_error {
            let _ = js_sys::Reflect::set(
                &obj,
                &"divergence".into(),
                &crate::session_sources::diagnostic(error),
            );
        }
        let _ = js_sys::Reflect::set(
            &obj,
            &"done".into(),
            &JsValue::from_bool(inner.finished.is_some()),
        );
        match &inner.finished {
            Some(s) => {
                let _ = js_sys::Reflect::set(&obj, &"state".into(), &JsValue::from_str(s));
            }
            None => {
                let _ = js_sys::Reflect::set(&obj, &"state".into(), &JsValue::NULL);
            }
        }
        let retired = inner
            .machine
            .irq_stats()
            .retired
            .wrapping_sub(retired_before);
        let _ = js_sys::Reflect::set(&obj, &"retired".into(), &JsValue::from_f64(retired as f64));
        Ok(obj.into())
    }

    /// Final/current guest-RAM SHA-256 for browser evidence. This is the `mem_digest` portion of the
    /// native snapshot contract; registers and device state are intentionally not encoded here.
    #[wasm_bindgen(js_name = stateDigest)]
    pub fn state_digest(&self) -> Result<String, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        Ok(inner.machine.snapshot().hex_digest())
    }

    /// E4-T01: arm/disarm the hot-PC + subsystem-time profiler for this boot. Arming injects a
    /// `performance.now()`-backed [`JsHostTimer`]; sampling is 1-in-~1024 retires + cold-path-only
    /// timing (~0 overhead). Returns `false` if no `performance` object is available to arm it.
    #[wasm_bindgen(js_name = setProfiling)]
    pub fn set_profiling(&self, on: bool) -> Result<bool, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        Ok(set_machine_profiling(&mut inner.machine, on))
    }

    /// E4-T01: the accumulated profile as a plain JS object — `{ totalNs, sampleCount, walkCount,
    /// collisions, regions: [{ pc, samples, pct }], subsystems: [{ name, ns }] }` — mirroring the
    /// `getStats` surface the UI already consumes. `pc` is a hex string (a guest PC exceeds 2^53).
    /// `top_k` (E4-T40c1) bounds the regions returned (default 10).
    #[wasm_bindgen(js_name = getProfile)]
    pub fn get_profile(&self, top_k: Option<u32>) -> Result<JsValue, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        let report = inner
            .machine
            .prof_report(inner.machine.prof_total_ns(), top_k.unwrap_or(10) as usize);
        let obj = js_sys::Object::new();
        let set = |k: &str, v: &JsValue| {
            let _ = js_sys::Reflect::set(&obj, &JsValue::from_str(k), v);
        };
        set("totalNs", &JsValue::from_f64(report.total_ns as f64));
        set(
            "sampleCount",
            &JsValue::from_f64(report.sample_count as f64),
        );
        set("walkCount", &JsValue::from_f64(report.walk_count as f64));
        set("collisions", &JsValue::from_f64(report.collisions as f64));
        let regions = js_sys::Array::new();
        for r in &report.top_regions {
            let o = js_sys::Object::new();
            let _ = js_sys::Reflect::set(
                &o,
                &JsValue::from_str("pc"),
                &JsValue::from_str(&format!("0x{:016x}", r.phys_pc)),
            );
            let _ = js_sys::Reflect::set(
                &o,
                &JsValue::from_str("samples"),
                &JsValue::from_f64(r.samples as f64),
            );
            let _ = js_sys::Reflect::set(&o, &JsValue::from_str("pct"), &JsValue::from_f64(r.pct));
            regions.push(&o);
        }
        set("regions", &regions);
        let subsystems = js_sys::Array::new();
        for (sub, ns) in &report.subsystem_ns {
            let o = js_sys::Object::new();
            let _ = js_sys::Reflect::set(
                &o,
                &JsValue::from_str("name"),
                &JsValue::from_str(sub.name()),
            );
            let _ =
                js_sys::Reflect::set(&o, &JsValue::from_str("ns"), &JsValue::from_f64(*ns as f64));
            subsystems.push(&o);
        }
        set("subsystems", &subsystems);
        let pause = report.jit_pause;
        let jit_pause = js_sys::Object::new();
        let set_pause = |k: &str, v: u64| {
            let _ = js_sys::Reflect::set(
                &jit_pause,
                &JsValue::from_str(k),
                &JsValue::from_f64(v as f64),
            );
        };
        set_pause("count", pause.count);
        set_pause("maxNs", pause.max_ns);
        set_pause("sumNs", pause.sum_ns);
        set_pause("overTarget", pause.over_target);
        set_pause("maxAttemptedBlocks", pause.max_attempted_blocks);
        set_pause("totalAttemptedBlocks", pause.total_attempted_blocks);
        set_pause("maxSubmittedBlocks", pause.max_submitted_blocks);
        set_pause("maxSubmittedBytes", pause.max_submitted_bytes);
        set_pause("totalSubmittedBlocks", pause.total_submitted_blocks);
        set_pause("runCount", pause.run_count);
        set_pause("lastRunAttemptedBlocks", pause.last_run_attempted_blocks);
        set_pause("maxRunAttemptedBlocks", pause.max_run_attempted_blocks);
        set_pause("lastRunSubmittedBlocks", pause.last_run_submitted_blocks);
        set_pause("maxRunSubmittedBlocks", pause.max_run_submitted_blocks);
        set_pause(
            "lastRunStagedNominations",
            pause.last_run_staged_nominations,
        );
        set_pause("maxRunStagedNominations", pause.max_run_staged_nominations);
        set_pause("lastFinalPumps", pause.last_final_pumps);
        set_pause("maxFinalPumps", pause.max_final_pumps);
        set_pause(
            "lastFinalAttemptedBlocks",
            pause.last_final_attempted_blocks,
        );
        set_pause("maxFinalAttemptedBlocks", pause.max_final_attempted_blocks);
        set_pause(
            "lastFinalSubmittedBlocks",
            pause.last_final_submitted_blocks,
        );
        set_pause("maxFinalSubmittedBlocks", pause.max_final_submitted_blocks);
        set("jitPause", &jit_pause);
        Ok(obj.into())
    }

    /// Queue host keystrokes for the guest's `ttyS0` (fed to the RX FIFO across `runChunk`s).
    #[wasm_bindgen(js_name = sendInput)]
    pub fn send_input(&self, bytes: &[u8]) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        if inner.input_capture.is_some() {
            inner.capture_input(session_input::UART_OFFER, bytes, false)?;
            return Ok(());
        }
        let progress = if let Some(input) = inner.unrecorded_input {
            if bytes.len() > session_input::MAX_UART_PENDING
                || inner.pending.len() > session_input::MAX_UART_PENDING - bytes.len()
            {
                return Err(JsError::new("unrecorded pending UART input exceeds 1 MiB"));
            }
            let at = inner
                .machine
                .live_unrecorded_work()
                .ok_or_else(|| JsError::new("unrecorded input owner missing"))?
                .transitions;
            Some(
                input
                    .offered(bytes.len() as u64, at)
                    .map_err(JsError::new)?,
            )
        } else {
            None
        };
        inner.pending.extend(bytes.iter().copied());
        inner.unrecorded_input = progress;
        Ok(())
    }

    /// Queue one guest-visible evdev keyboard event. Call `syncKeyboard` after the host's
    /// keydown/keyup event (or after a batch of related events) to publish the frame with its
    /// `SYN_REPORT`; browser repeat events must not call this method as key-downs.
    #[wasm_bindgen(js_name = sendKeyboardEvent)]
    pub fn send_keyboard_event(
        &self,
        event_type: u16,
        code: u16,
        value: i32,
    ) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        if inner.input_capture.is_some() {
            inner.capture_input(
                session_input::KEY,
                &session_input::event_bytes(event_type, code, value),
                false,
            )?;
            return Ok(());
        }
        let state = inner
            .machine
            .keyboard_input()
            .ok_or_else(|| JsError::new("keyboard input is not attached"))?;
        state.borrow_mut().inject_event(event_type, code, value);
        Ok(())
    }

    /// Return the latest host-owned LED state reported by the guest keyboard driver. A null
    /// result means that this machine was assembled without the virtio-input keyboard capability.
    #[wasm_bindgen(js_name = keyboardLedState)]
    pub fn keyboard_led_state(&self) -> Result<JsValue, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        let Some(leds) = inner.machine.keyboard_leds() else {
            return Ok(JsValue::NULL);
        };
        let state = leds
            .try_borrow()
            .map_err(|_| JsError::new("keyboard LED state busy"))?;
        let object = js_sys::Object::new();
        let _ = js_sys::Reflect::set(
            &object,
            &JsValue::from_str("numLock"),
            &JsValue::from_bool(state.num_lock),
        );
        let _ = js_sys::Reflect::set(
            &object,
            &JsValue::from_str("capsLock"),
            &JsValue::from_bool(state.caps_lock),
        );
        let _ = js_sys::Reflect::set(
            &object,
            &JsValue::from_str("scrollLock"),
            &JsValue::from_bool(state.scroll_lock),
        );
        Ok(object.into())
    }

    /// Inspect the actual host-side keyboard input queue and its bounded-drop counters.
    /// A null result means that this machine was assembled without the virtio-input keyboard.
    /// This is diagnostic-only: it does not drain, resize, or otherwise mutate the device.
    #[wasm_bindgen(js_name = inputDeviceStats)]
    pub fn input_device_stats(&self) -> Result<JsValue, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        let Some(state) = inner.machine.keyboard_input() else {
            return Ok(JsValue::NULL);
        };
        let state = state
            .try_borrow()
            .map_err(|_| JsError::new("keyboard input stats busy"))?;
        let object = js_sys::Object::new();
        let set = |key: &str, value: JsValue| {
            let _ = js_sys::Reflect::set(&object, &JsValue::from_str(key), &value);
        };
        set(
            "pendingEventBudget",
            (state.pending_event_budget() as f64).into(),
        );
        set("pendingEvents", (state.pending_events() as f64).into());
        set("pendingFrames", (state.pending_frames() as f64).into());
        set("droppedFrames", (state.dropped_frames as f64).into());
        set("droppedEvents", (state.dropped_events as f64).into());
        set(
            "statusEventsServed",
            (state.status_events_served as f64).into(),
        );
        set("rejectedEvents", (state.rejected_events as f64).into());
        Ok(object.into())
    }

    /// Publish the current host keyboard frame by appending `EV_SYN/SYN_REPORT`.
    #[wasm_bindgen(js_name = syncKeyboard)]
    pub fn sync_keyboard(&self) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        if inner.input_capture.is_some() {
            inner.capture_input(session_input::KEY_SYNC, &[], false)?;
            return Ok(());
        }
        let state = inner
            .machine
            .keyboard_input()
            .ok_or_else(|| JsError::new("keyboard input is not attached"))?;
        state.borrow_mut().sync();
        Ok(())
    }

    /// Queue one guest-visible absolute-tablet event. Call `syncTablet` after the complete DOM
    /// pointer frame so the guest receives exactly one `EV_SYN/SYN_REPORT` terminator.
    #[wasm_bindgen(js_name = sendTabletEvent)]
    pub fn send_tablet_event(&self, event_type: u16, code: u16, value: i32) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        if inner.input_capture.is_some() {
            inner.capture_input(
                session_input::TABLET,
                &session_input::event_bytes(event_type, code, value),
                false,
            )?;
            return Ok(());
        }
        let state = inner
            .machine
            .tablet_input()
            .ok_or_else(|| JsError::new("tablet input is not attached"))?;
        state.borrow_mut().inject_event(event_type, code, value);
        Ok(())
    }

    /// Publish the current host absolute-tablet frame with `EV_SYN/SYN_REPORT`.
    #[wasm_bindgen(js_name = syncTablet)]
    pub fn sync_tablet(&self) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        if inner.input_capture.is_some() {
            inner.capture_input(session_input::TABLET_SYNC, &[], false)?;
            return Ok(());
        }
        let state = inner
            .machine
            .tablet_input()
            .ok_or_else(|| JsError::new("tablet input is not attached"))?;
        state.borrow_mut().sync();
        Ok(())
    }

    /// Queue one guest-visible relative-mouse event. Call `syncMouse` after the complete DOM
    /// pointer frame so the guest receives exactly one `EV_SYN/SYN_REPORT` terminator.
    #[wasm_bindgen(js_name = sendMouseEvent)]
    pub fn send_mouse_event(&self, event_type: u16, code: u16, value: i32) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        if inner.input_capture.is_some() {
            inner.capture_input(
                session_input::MOUSE,
                &session_input::event_bytes(event_type, code, value),
                false,
            )?;
            return Ok(());
        }
        let state = inner
            .machine
            .mouse_input()
            .ok_or_else(|| JsError::new("mouse input is not attached"))?;
        state.borrow_mut().inject_event(event_type, code, value);
        Ok(())
    }

    /// Publish the current host relative-mouse frame with `EV_SYN/SYN_REPORT`.
    #[wasm_bindgen(js_name = syncMouse)]
    pub fn sync_mouse(&self) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        if inner.input_capture.is_some() {
            inner.capture_input(session_input::MOUSE_SYNC, &[], false)?;
            return Ok(());
        }
        let state = inner
            .machine
            .mouse_input()
            .ok_or_else(|| JsError::new("mouse input is not attached"))?;
        state.borrow_mut().sync();
        Ok(())
    }

    #[wasm_bindgen(js_name = fileTransferReady)]
    pub fn file_transfer_ready(&self, slot: u32) -> Result<bool, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        Ok(inner
            .file_transfers
            .as_ref()
            .is_some_and(|transfers| transfers.ready(slot as usize)))
    }

    #[wasm_bindgen(js_name = setFileDownloadReady)]
    pub fn set_file_download_ready(&self, ready: bool) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_capture_mutation()?;
        inner
            .file_transfers
            .as_mut()
            .ok_or_else(|| JsError::new("file transfer requires a slirp boot"))?
            .set_download_ready(ready);
        Ok(())
    }

    #[wasm_bindgen(js_name = beginFileUpload)]
    pub fn begin_file_upload(
        &self,
        slot: u32,
        name: String,
        total: u32,
        sha256_hex: String,
    ) -> Result<u32, JsError> {
        let sha256 = browser_file_transfer::parse_sha256(&sha256_hex)
            .map_err(|error| JsError::new(&format!("file upload SHA-256: {error:?}")))?;
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        if inner.input_capture.is_some() {
            let payload = session_input::upload_begin(slot, &name, total, &sha256_hex)
                .map_err(|e| JsError::new(&e))?;
            let outcome = inner.capture_input(session_input::UPLOAD_BEGIN, &payload, false)?;
            return if outcome[0] == 0 {
                Ok(outcome[1] as u32)
            } else {
                Err(JsError::new("recorded begin upload refusal"))
            };
        }
        inner
            .file_transfers
            .as_mut()
            .ok_or_else(|| JsError::new("file transfer requires a slirp boot"))?
            .begin_upload(slot as usize, name, total as u64, sha256)
            .map_err(|error| JsError::new(&format!("begin file upload: {error:?}")))
    }

    #[wasm_bindgen(js_name = pushFileUpload)]
    pub fn push_file_upload(
        &self,
        stream: u32,
        bytes: &[u8],
        finished: bool,
    ) -> Result<u32, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        if inner.input_capture.is_some() {
            if bytes.len() > wasm_vm_core::session_clock::MAX_PAYLOAD - 5 {
                return Err(JsError::new("file input chunk exceeds bound"));
            }
            let payload = [
                stream.to_le_bytes().as_slice(),
                &[u8::from(finished)],
                bytes,
            ]
            .concat();
            let outcome = inner.capture_input(session_input::UPLOAD_PUSH, &payload, false)?;
            return if outcome[0] == 0 {
                Ok(outcome[2] as u32)
            } else {
                Err(JsError::new("recorded upload chunk refusal"))
            };
        }
        let buffered = inner
            .file_transfers
            .as_mut()
            .ok_or_else(|| JsError::new("file transfer requires a slirp boot"))?
            .push_upload(stream, bytes, finished)
            .map_err(|error| JsError::new(&format!("push file upload: {error:?}")))?;
        Ok(buffered as u32)
    }

    #[wasm_bindgen(js_name = cancelFileUpload)]
    pub fn cancel_file_upload(&self, stream: u32) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        if inner.input_capture.is_some() {
            let outcome =
                inner.capture_input(session_input::UPLOAD_CANCEL, &stream.to_le_bytes(), false)?;
            return if outcome[0] == 0 {
                Ok(())
            } else {
                Err(JsError::new("recorded upload cancellation refusal"))
            };
        }
        inner
            .file_transfers
            .as_mut()
            .ok_or_else(|| JsError::new("file transfer requires a slirp boot"))?
            .cancel(stream)
            .map_err(|error| JsError::new(&format!("cancel file upload: {error:?}")))
    }

    #[wasm_bindgen(js_name = dismissFileUpload)]
    pub fn dismiss_file_upload(&self, stream: u32) -> Result<bool, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_capture_mutation()?;
        Ok(inner
            .file_transfers
            .as_mut()
            .is_some_and(|transfers| transfers.dismiss_upload(stream)))
    }

    #[wasm_bindgen(js_name = cancelFileDownload)]
    pub fn cancel_file_download(&self, id: u32) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_capture_mutation()?;
        inner
            .file_transfers
            .as_mut()
            .ok_or_else(|| JsError::new("file transfer requires a slirp boot"))?
            .cancel_download(id)
            .map_err(|error| JsError::new(&format!("cancel file download: {error:?}")))
    }

    #[wasm_bindgen(js_name = finishFileDownload)]
    pub fn finish_file_download(&self, id: u32, success: bool) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_capture_mutation()?;
        inner
            .file_transfers
            .as_mut()
            .ok_or_else(|| JsError::new("file transfer requires a slirp boot"))?
            .finish_download(id, success)
            .map_err(|error| JsError::new(&format!("finish file download: {error:?}")))
    }

    #[wasm_bindgen(js_name = fileTransferStatus)]
    pub fn file_transfer_status(&self) -> Result<String, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        Ok(inner.file_transfers.as_ref().map_or_else(
            || "{\"maxBuffered\":0,\"uploads\":[],\"downloads\":[]}".into(),
            |t| t.status_json(),
        ))
    }

    /// E3-T21d: the persistent driver calls this right after `persistPending` so a durable IndexedDB
    /// flush pause — during which the guest is frozen and cannot ACK or heartbeat an in-flight file
    /// transfer — does not accrue against the WVFT idle-timeout budget. No-op when nothing is
    /// transferring or off the slirp path.
    #[wasm_bindgen(js_name = noteFileTransferPersist)]
    pub fn note_file_transfer_persist(&self) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        if let Some(transfers) = inner.file_transfers.as_mut() {
            transfers.note_persist();
        }
        Ok(())
    }

    #[wasm_bindgen(js_name = takeFileDownloadChunk)]
    pub fn take_file_download_chunk(&self, id: u32) -> Result<js_sys::Uint8Array, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_capture_mutation()?;
        let bytes = inner
            .file_transfers
            .as_mut()
            .and_then(|transfers| transfers.take_download_chunk(id))
            .unwrap_or_default();
        Ok(js_sys::Uint8Array::from(bytes.as_slice()))
    }

    #[wasm_bindgen(js_name = dismissFileDownload)]
    pub fn dismiss_file_download(&self, id: u32) -> Result<bool, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_capture_mutation()?;
        Ok(inner
            .file_transfers
            .as_mut()
            .is_some_and(|transfers| transfers.dismiss_download(id)))
    }

    /// E3-T02: the chunk indices the virtio-blk device is currently parked on (guest reads awaiting a
    /// lazy fetch). Empty for a non-chunked boot or when nothing is parked. The JS driver calls this
    /// after each `runChunk` and, if non-empty, awaits `fetchPending` before the next `runChunk`.
    #[wasm_bindgen(js_name = pendingChunks)]
    pub fn pending_chunks(&self) -> Result<Vec<u32>, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        Ok(inner
            .machine
            .pending_blk_chunks()
            .into_iter()
            .map(|c| c as u32)
            .collect())
    }

    /// E3-T02: fetch (and hash-verify) every chunk the device is parked on, populating the store so
    /// the next `runChunk` completes the parked reads. Resolves to the number of chunks newly made
    /// resident. No-op (0) for a non-chunked boot. Must not run concurrently with `runChunk` (both
    /// borrow the machine); the JS driver alternates them.
    #[wasm_bindgen(js_name = fetchPending)]
    pub async fn fetch_pending(&self) -> Result<u32, JsError> {
        // Clone the fetch handle and snapshot the parked chunks under a brief borrow, then release it
        // BEFORE awaiting — an `await` while holding `inner` would alias the borrow on re-entry.
        let (state, pending) = {
            let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
            match &inner.fetch {
                Some(s) => (s.clone(), inner.machine.pending_blk_chunks()),
                None => return Ok(0),
            }
        };
        Ok(http_fetch::fetch_pending(&state, &pending).await)
    }

    /// E5-T34a: install the whole raw base image (already downloaded + SHA-256 checked by the
    /// loader) as the chunk source, so every chunk is served from it with no network request. The
    /// `Uint8Array` stays in JS memory; each chunk is sliced, hash-verified, and cached on demand.
    /// Errors unless this is a chunked boot and `image.length == manifest.image_len`.
    #[wasm_bindgen(js_name = setLocalImage)]
    pub fn set_local_image(&self, image: js_sys::Uint8Array) -> Result<(), JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        let state = inner
            .fetch
            .as_ref()
            .ok_or_else(|| JsError::new("setLocalImage: not a chunked boot"))?;
        state.set_local_image(image).map_err(|e| match e {
            wasm_vm_storage::LocalImageError::SizeMismatch { expected, got } => JsError::new(
                &format!("setLocalImage: image is {got} bytes, manifest image_len is {expected}"),
            ),
            wasm_vm_storage::LocalImageError::TooLarge { image_len } => JsError::new(&format!(
                "setLocalImage: {image_len}-byte image exceeds the 32-bit typed-array range"
            )),
        })
    }

    /// E3-T05: durably flush the overlay's pending writes to IndexedDB. Resolves to the number of
    /// blocks persisted; its Promise resolves only after the IndexedDB transaction `complete` event
    /// (`durability` per the store), so a caller that awaits it knows the writes survive a reload. A
    /// block re-written during the flush is NOT marked persisted (generation guard) and is flushed
    /// next call — never lost. No-op (0) for a non-persistent boot. Must not run concurrently with
    /// `runChunk` (both borrow the machine); the JS driver alternates them.
    #[wasm_bindgen(js_name = persistPending)]
    pub async fn persist_pending(&self) -> Result<u32, JsError> {
        // Clone the store handle + shared queue out under a brief borrow; never hold it across await.
        let (idb, queue, overlay_meta, current_generation) = {
            let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
            match &inner.persist {
                Some((idb, q, meta)) => (
                    idb.clone(),
                    q.clone(),
                    *meta,
                    inner.machine.overlay_generation(),
                ),
                None => return Ok(0),
            }
        };
        let batch = queue.borrow().pending_flush(); // (block, generation, bytes)
        if batch.is_empty() {
            return Ok(0);
        }
        let blocks: Vec<(u64, [u8; wasm_vm_storage::OVERLAY_BLOCK])> =
            batch.iter().map(|(b, _, bytes)| (*b, *bytes)).collect();
        let next_generation = current_generation.saturating_add(1);
        let next_meta = overlay_meta.with_generation(next_generation);
        if let Err(e) = idb
            .persist_overlay_batch(&blocks, &next_meta.to_bytes())
            .await
        {
            // E3-T10: classify the failure. On QuotaExceeded we DELIBERATELY do NOT
            // mark_persisted — the dirty blocks stay pending and the persistent virtio WRITE that
            // produced them remains outside the used ring. Freeing space + retry may complete it;
            // Continue read-only resolves it with IOERR. The error is tagged so the loader can
            // pause + show the quota dialog (vs a generic failure).
            let name = e.as_string().unwrap_or_else(|| format!("{e:?}"));
            let kind = storage_err::StorageError::classify(&name);
            if kind.is_quota() {
                return Err(JsError::new(&format!("StorageFull: {name}")));
            }
            return Err(JsError::new(&format!("IndexedDB persist: {name}")));
        }
        // Mark exactly what was flushed (generation-guarded) — a mid-flush re-write stays pending.
        let pairs: Vec<(u64, u64)> = batch.iter().map(|(b, g, _)| (*b, *g)).collect();
        queue.borrow_mut().mark_persisted(&pairs);
        // The IndexedDB transaction committed both the blocks and this generation. Advance the
        // machine only after that strict durability barrier; a reload can therefore never observe
        // a newer in-memory generation whose disk bytes did not commit.
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        if inner.machine.overlay_generation() == current_generation {
            inner.machine.advance_overlay_generation();
        }
        Ok(batch.len() as u32)
    }

    // ── E3-T12d: browser resume-snapshot persistence + restore selection ──────────────────────────

    /// Take a whole-machine resume snapshot and return its bytes as a `Uint8Array`. NOT async and NOT
    /// persisting — kept synchronous so the `RefCell` borrow is never held across an `await` (the JS
    /// caller may drive persistence itself, or use [`Self::persist_snapshot`]). `save_resume` quiesces
    /// virtio-blk first; if the in-flight set cannot drain, the error message starts with
    /// `"not_quiesced"` so the caller can retry rather than treat it as a hard failure; any other error
    /// starts with `"save_error"`.
    #[wasm_bindgen(js_name = saveSnapshot)]
    pub fn save_snapshot(&self) -> Result<JsValue, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_unrecorded_mutation()?;
        inner.refuse_capture_mutation()?;
        let blob = inner.machine.save_resume().map_err(|e| match e {
            resume::SnapshotError::NotQuiesced { reason, in_flight } => {
                JsError::new(&format!("not_quiesced: {reason:?} in_flight={in_flight}"))
            }
            other => JsError::new(&format!("save_error: {other:?}")),
        })?;
        Ok(js_sys::Uint8Array::from(&blob[..]).into())
    }

    /// Convenience: take a resume snapshot AND durably persist it to the snapshot IndexedDB store in one
    /// call. The `RefCell` borrow is scoped to `save_resume` + reading `snapshot_base`; the store I/O
    /// runs after it is dropped, never across the borrow. The write counter keeps a lease release
    /// from handing the namespace to another tab until this async operation has committed. No-op
    /// error `"not_persistent"` off the persistent path (there is no snapshot store to write to).
    #[wasm_bindgen(js_name = persistSnapshot)]
    pub async fn persist_snapshot(&self) -> Result<(), JsError> {
        let (blob, base, write_count) = {
            let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
            inner.refuse_unrecorded_mutation()?;
            let Some(base) = inner.snapshot_base else {
                return Err(JsError::new("not_persistent"));
            };
            if inner.snapshot_read_only {
                return Err(JsError::new("read_only"));
            }
            let blob = inner.machine.save_resume().map_err(|e| match e {
                resume::SnapshotError::NotQuiesced { reason, in_flight } => {
                    JsError::new(&format!("not_quiesced: {reason:?} in_flight={in_flight}"))
                }
                other => JsError::new(&format!("save_error: {other:?}")),
            })?;
            let write_count = inner.snapshot_write_count.clone();
            write_count.set(write_count.get().saturating_add(1));
            (blob, base, write_count)
        };
        let result = async {
            let store = snapshot_store::SnapshotStore::open(&base)
                .await
                .map_err(|e| JsError::new(&format!("snapshot open: {e:?}")))?;
            store
                .save(&blob, &base)
                .await
                .map_err(|e| JsError::new(&format!("snapshot save: {e:?}")))?;
            Ok(())
        }
        .await;
        finish_snapshot_write(&write_count);
        result
    }

    /// Permanently relinquish this machine's snapshot-writer role. Web Locks releases are dynamic:
    /// another tab may acquire the same namespace while this controller is still alive, so the
    /// construction-time read-only bit alone is not a sufficient fence for a stale controller. New
    /// writes are fenced immediately, while writes that already passed the check are allowed to
    /// finish before this method resolves. There is intentionally no inverse operation; a new
    /// machine must acquire the writer lock before it can save or import snapshots.
    #[wasm_bindgen(js_name = relinquishSnapshotWriter)]
    pub async fn relinquish_snapshot_writer(&self) -> Result<(), JsError> {
        let write_count = {
            let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
            inner.refuse_unrecorded_mutation()?;
            inner.snapshot_read_only = true;
            inner.snapshot_write_count.clone()
        };
        wait_for_snapshot_writes(write_count).await;
        Ok(())
    }

    /// Read the persisted snapshot blob back (reassembled), or `null` if none is stored / not on the
    /// persistent path. Async (IndexedDB). This is the export/debug surface; production restore uses
    /// [`Self::restore_stored_snapshot`] so the blob never crosses the wasm/JS boundary as a second
    /// whole-payload copy.
    #[wasm_bindgen(js_name = readStoredSnapshot)]
    pub async fn read_stored_snapshot(&self) -> Result<JsValue, JsError> {
        let base = {
            let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
            inner.refuse_unrecorded_mutation()?;
            match inner.snapshot_base {
                Some(base) => base,
                None => return Ok(JsValue::NULL),
            }
        };
        let store = snapshot_store::SnapshotStore::open(&base)
            .await
            .map_err(|e| JsError::new(&format!("snapshot open: {e:?}")))?;
        match store
            .load()
            .await
            .map_err(|e| JsError::new(&format!("snapshot load: {e:?}")))?
        {
            Some(blob) => Ok(js_sys::Uint8Array::from(&blob[..]).into()),
            None => Ok(JsValue::NULL),
        }
    }

    /// Load and, only when coherent, apply the persisted snapshot directly inside wasm. The stored
    /// blob is held by one Rust allocation while the coherence header is checked and the machine is
    /// restored; unlike `readStoredSnapshot` this path does not create a JS `Uint8Array` boundary copy.
    /// Returns the same typed decision code as `restoreDecisionCode`, with no machine mutation for a
    /// missing, corrupt, foreign, or stale snapshot.
    #[wasm_bindgen(js_name = restoreStoredSnapshot)]
    pub async fn restore_stored_snapshot(&self) -> Result<String, JsError> {
        let base = {
            let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
            inner.refuse_unrecorded_mutation()?;
            inner.refuse_capture_mutation()?;
            match inner.snapshot_base {
                Some(base) => base,
                None => return Ok("missing".to_string()),
            }
        };
        let store = snapshot_store::SnapshotStore::open(&base)
            .await
            .map_err(|e| JsError::new(&format!("snapshot open: {e:?}")))?;
        let Some(blob) = store
            .load()
            .await
            .map_err(|e| JsError::new(&format!("snapshot load: {e:?}")))?
        else {
            return Ok("missing".to_string());
        };

        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        // The identity is immutable for the lifetime of a machine, but re-check it at the commit
        // point so an unusual concurrent host callback cannot restore into a different namespace.
        let Some(current_base) = inner.snapshot_base else {
            return Ok("missing".to_string());
        };
        if current_base != base {
            return Ok("foreign_image".to_string());
        }
        let decision = resume::RestoreDecision::decide(
            Some(&blob),
            &build_core_hash(),
            &base,
            inner.machine.overlay_generation(),
        );
        if decision.is_resume() {
            inner.machine.load_resume(&blob).map_err(|e| {
                JsError::new(resume::ColdBootReason::from_snapshot_error(&e).code())
            })?;
            inner.owned_http = None;
        }
        Ok(decision.code().to_string())
    }

    /// Persist an externally supplied snapshot blob (AC3 import) into the snapshot store for THIS boot's
    /// base image. The blob is bound to this base's namespace; a foreign blob imported here still fails
    /// the coherence guard on restore. Framing-corrupt input is replaced by a corrupt marker, and a
    /// same-size payload mutation is checked against the digest of the previously published snapshot;
    /// both paths make the next decision typed `"corrupt"` rather than falsely `"resume"`. The live
    /// machine and overlay are not mutated. The write counter keeps lease release behind this full
    /// namespace mutation. Error `"not_persistent"` off the persistent path.
    #[wasm_bindgen(js_name = importStoredSnapshot)]
    pub async fn import_stored_snapshot(&self, blob: Vec<u8>) -> Result<(), JsError> {
        let (base, current_generation, write_count) = {
            let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
            inner.refuse_unrecorded_mutation()?;
            if inner.snapshot_read_only {
                return Err(JsError::new("read_only"));
            }
            let base = match inner.snapshot_base {
                Some(base) => base,
                None => return Err(JsError::new("not_persistent")),
            };
            let write_count = inner.snapshot_write_count.clone();
            write_count.set(write_count.get().saturating_add(1));
            (base, inner.machine.overlay_generation(), write_count)
        };
        let result = async {
            let store = snapshot_store::SnapshotStore::open(&base)
                .await
                .map_err(|e| JsError::new(&format!("snapshot open: {e:?}")))?;
            let previous = store
                .read_meta()
                .await
                .map_err(|e| JsError::new(&format!("snapshot metadata: {e:?}")))?
                .and_then(|bytes| wasm_vm_storage::SnapshotMeta::from_bytes(&bytes).ok())
                .filter(|meta| meta.base_binding == base && meta.total_len > 0);
            if resume::validate_container(&blob).is_err() {
                store
                    .mark_corrupt(&base)
                    .await
                    .map_err(|e| JsError::new(&format!("snapshot corrupt marker: {e:?}")))?;
                return Ok(());
            }
            let imported_digest: [u8; 32] = Sha256::digest(&blob).into();
            let decision = resume::RestoreDecision::decide(
                Some(&blob),
                &build_core_hash(),
                &base,
                current_generation,
            );
            if decision.is_resume()
                && previous.is_some_and(|meta| {
                    meta.total_len != blob.len() as u64 || meta.blob_sha256 != imported_digest
                })
            {
                store
                    .mark_corrupt(&base)
                    .await
                    .map_err(|e| JsError::new(&format!("snapshot corrupt marker: {e:?}")))?;
                return Ok(());
            }
            store
                .save(&blob, &base)
                .await
                .map_err(|e| JsError::new(&format!("snapshot import: {e:?}")))?;
            Ok(())
        }
        .await;
        finish_snapshot_write(&write_count);
        result
    }

    /// The current overlay commit generation (the snapshot coherence's third binding). `u64` fits
    /// exactly in an `f64` for every realistic generation count.
    #[wasm_bindgen(js_name = overlayGeneration)]
    pub fn overlay_generation(&self) -> Result<f64, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        Ok(inner.machine.overlay_generation() as f64)
    }

    /// Advance the overlay commit generation and return the new value. A stored snapshot taken before
    /// the advance now fails the coherence guard (`"stale"`) — this is how a durable overlay commit
    /// invalidates a now-inconsistent CPU/RAM snapshot.
    #[wasm_bindgen(js_name = advanceOverlayGeneration)]
    pub fn advance_overlay_generation(&self) -> Result<f64, JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_unrecorded_mutation()?;
        Ok(inner.machine.advance_overlay_generation() as f64)
    }

    /// The header-level resume-vs-cold-boot verdict for `stored` (the reassembled blob, or `None`),
    /// against THIS boot's build identity + base binding + `current_generation`. Returns the stable
    /// code (`"resume"`/`"missing"`/`"corrupt"`/`"foreign_build"`/`"foreign_image"`/`"stale"`). The
    /// raw resume decision uses the in-memory resume identity, independent of IndexedDB.
    #[wasm_bindgen(js_name = restoreDecisionCode)]
    pub fn restore_decision_code(
        &self,
        stored: Option<Vec<u8>>,
        current_generation: f64,
    ) -> Result<String, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        let Some(base) = inner.resume_base else {
            return Ok("missing".to_string());
        };
        let core = build_core_hash();
        let decision = resume::RestoreDecision::decide(
            stored.as_deref(),
            &core,
            &base,
            current_generation as u64,
        );
        Ok(decision.code().to_string())
    }

    /// Restore machine state from a resume blob (all-or-nothing; the coherence header is validated
    /// FIRST). A rejected blob is mapped through [`resume::ColdBootReason`] so the JS boundary gets the
    /// typed reason (`"missing"`/`"corrupt"`/`"foreign_build"`/`"foreign_image"`/`"stale"`) in the error
    /// message rather than a device-internal string. NOT async (pure state application).
    #[wasm_bindgen(js_name = loadSnapshotBlob)]
    pub fn load_snapshot_blob(&self, blob: Vec<u8>) -> Result<(), JsError> {
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_unrecorded_mutation()?;
        inner.refuse_capture_mutation()?;
        inner
            .machine
            .load_resume(&blob)
            .map_err(|e| JsError::new(resume::ColdBootReason::from_snapshot_error(&e).code()))?;
        inner.owned_http = None;
        Ok(())
    }

    /// Consume one streamed container without another JS-to-Wasm snapshot copy. The same complete
    /// framing, identity and transactional component checks run before any guest mutation.
    #[wasm_bindgen(js_name = restoreSnapshotBuffer)]
    pub fn restore_snapshot_buffer(&self, buffer: SnapshotBuffer) -> Result<String, JsError> {
        let blob = buffer.staging.finish().map_err(JsError::new)?;
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_unrecorded_mutation()?;
        inner.refuse_capture_mutation()?;
        let Some(base) = inner.resume_base else {
            return Ok("missing".to_string());
        };
        let decision = resume::RestoreDecision::decide(
            Some(&blob),
            &build_core_hash(),
            &base,
            inner.machine.overlay_generation(),
        );
        if !decision.is_resume() {
            return Ok(decision.code().to_string());
        }
        inner
            .machine
            .load_resume(&blob)
            .map_err(|e| JsError::new(resume::ColdBootReason::from_snapshot_error(&e).code()))?;
        inner.owned_http = None;
        Ok("resume".to_string())
    }

    /// E4 restore-on-first-load (busybox boot-snapshot): stamp THIS machine's coherence identity so a
    /// shipped, build-time boot snapshot can be restored on the initramfs path (which otherwise has no
    /// snapshot identity). This explicitly stamps the raw resume identity and the snapshot namespace.
    ///
    /// The core identity is [`build_core_hash`] (the crate version), so a snapshot produced by a
    /// DIFFERENT build fails the `CoreHashMismatch` guard and the caller falls back to a cold boot —
    /// the guard is bound, never bypassed. `base_id` (32 bytes) binds the snapshot to a specific
    /// kernel+initramfs pair (the JS caller derives it from the boot manifest's artifact hashes); a
    /// snapshot for a different kernel/initramfs fails `BaseImageMismatch`. Overlay generation stays 0
    /// (the initramfs path has no durable overlay to invalidate against).
    #[wasm_bindgen(js_name = stampBootSnapshotIdentity)]
    pub fn stamp_boot_snapshot_identity(&self, base_id: &[u8]) -> Result<(), JsError> {
        if base_id.len() != 32 {
            return Err(JsError::new(
                "stampBootSnapshotIdentity: base_id must be 32 bytes",
            ));
        }
        let mut base = [0u8; 32];
        base.copy_from_slice(base_id);
        let mut inner = self.inner.try_borrow_mut().map_err(|_| reentrant())?;
        inner.refuse_unrecorded_mutation()?;
        inner.machine.set_snapshot_identity(build_core_hash(), base);
        inner.resume_base = Some(base);
        inner.snapshot_base = Some(base);
        Ok(())
    }

    /// E3-T10 (critic BUG-4): close the IndexedDB connection so a `deleteDatabase` (reset-disk)
    /// can proceed instead of blocking on our open handle. Call before wiping; the machine must
    /// not persist afterward. No-op off the persistent path.
    #[wasm_bindgen(js_name = closeStorage)]
    pub fn close_storage(&self) -> Result<(), JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        if let Some((idb, _, _)) = &inner.persist {
            idb.close();
        }
        Ok(())
    }

    /// E3-T10: flip the disk to read-only at runtime — the "continue read-only" choice after a
    /// storage-quota hit. Subsequent guest writes get EIO (VIRTIO_BLK_F_RO / BlockError::ReadOnly)
    /// so the guest sees an honest I/O error instead of a silently-undurable write. No-op off the
    /// persistent path. Returns true if a disk flag was flipped.
    #[wasm_bindgen(js_name = setDiskReadOnly)]
    pub fn set_disk_read_only(&self) -> Result<bool, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        match &inner.disk_ro {
            Some(cell) => {
                cell.set(true);
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// E3-T10: whether the overlay has unpersisted (dirty) blocks. In persistent writer mode these
    /// belong to a virtio WRITE that has not been acknowledged; the quota dialog uses this to say
    /// Retry may still complete it, while Continue returns IOERR.
    #[wasm_bindgen(js_name = hasUnpersisted)]
    pub fn has_unpersisted(&self) -> Result<bool, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        Ok(inner
            .persist
            .as_ref()
            .is_some_and(|(_, q, _)| !q.borrow().is_empty()))
    }

    /// E3-T08/E3-T10 persistence pressure —
    /// `{ pendingBlocks, pendingBytes, flushWaiting, writeWaiting }`. The JS pump persists
    /// immediately when a guest WRITE or FLUSH is parked awaiting durable commit; pending bytes
    /// over the configured threshold remain the generic write-back backpressure signal. Zeros for
    /// non-persistent boots.
    #[wasm_bindgen(js_name = persistStats)]
    pub fn persist_stats(&self) -> Result<JsValue, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        let obj = js_sys::Object::new();
        let (blocks, flush_waiting, write_waiting) = match &inner.persist {
            Some((_, q, _)) => {
                let n = q.borrow().unpersisted_count();
                (
                    n,
                    inner.machine.blk_flush_waiting(),
                    inner.machine.blk_write_waiting(),
                )
            }
            None => (0, false, false),
        };
        let _ = js_sys::Reflect::set(
            &obj,
            &"pendingBlocks".into(),
            &JsValue::from_f64(blocks as f64),
        );
        let _ = js_sys::Reflect::set(
            &obj,
            &"pendingBytes".into(),
            &JsValue::from_f64((blocks * wasm_vm_storage::OVERLAY_BLOCK) as f64),
        );
        let _ = js_sys::Reflect::set(
            &obj,
            &"flushWaiting".into(),
            &JsValue::from_bool(flush_waiting),
        );
        let _ = js_sys::Reflect::set(
            &obj,
            &"writeWaiting".into(),
            &JsValue::from_bool(write_waiting),
        );
        Ok(obj.into())
    }

    /// E3-T02/T03 instrumentation: `{ fetches, bytes, error, cache }` — chunk fetches + bytes
    /// transferred (pass-4 acceptance), the first fetch error (or null), and the E3-T03 cache metrics
    /// `{ hits, misses, evictions, residentBytes, budgetBytes }`. A non-chunked boot reports zeros.
    #[wasm_bindgen(js_name = fetchStats)]
    pub fn fetch_stats(&self) -> Result<JsValue, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        let obj = js_sys::Object::new();
        let set_num = |o: &js_sys::Object, k: &str, v: f64| {
            let _ = js_sys::Reflect::set(o, &k.into(), &JsValue::from_f64(v));
        };
        match &inner.fetch {
            Some(s) => {
                set_num(&obj, "fetches", s.fetch_count.get() as f64);
                set_num(&obj, "bytes", s.bytes_transferred.get() as f64);
                // E5-T34a: chunks served from the prefilled whole image (no network).
                set_num(&obj, "localHits", s.local_hits.get() as f64);
                set_num(&obj, "localBytes", s.local_bytes.get() as f64);
                let _ = js_sys::Reflect::set(
                    &obj,
                    &"localImage".into(),
                    &JsValue::from_bool(s.has_local_image()),
                );
                let _ = js_sys::Reflect::set(
                    &obj,
                    &"error".into(),
                    &match s.last_error.borrow().clone() {
                        Some(e) => JsValue::from_str(&e),
                        None => JsValue::NULL,
                    },
                );
                let m = s.store.borrow().metrics();
                let budget = s.store.borrow().budget_bytes();
                let cache = js_sys::Object::new();
                set_num(&cache, "hits", m.hits as f64);
                set_num(&cache, "misses", m.misses as f64);
                set_num(&cache, "evictions", m.evictions as f64);
                set_num(&cache, "residentBytes", m.bytes_resident as f64);
                set_num(&cache, "budgetBytes", budget as f64);
                let _ = js_sys::Reflect::set(&obj, &"cache".into(), &cache.into());
                // E3-T03 prefetch accuracy: prefetched chunks later HIT by a guest read / prefetched.
                let prefetch = js_sys::Object::new();
                set_num(&prefetch, "issued", m.prefetch_issued as f64);
                set_num(&prefetch, "used", m.prefetch_used as f64);
                set_num(&prefetch, "profileEntries", s.boot_profile.len() as f64);
                let acc = m
                    .prefetch_used
                    .saturating_mul(100)
                    .checked_div(m.prefetch_issued)
                    .unwrap_or(0);
                set_num(&prefetch, "accuracyPct", acc as f64);
                let _ = js_sys::Reflect::set(&obj, &"prefetch".into(), &prefetch.into());
            }
            None => {
                set_num(&obj, "fetches", 0.0);
                set_num(&obj, "bytes", 0.0);
                set_num(&obj, "localHits", 0.0);
                set_num(&obj, "localBytes", 0.0);
                let _ = js_sys::Reflect::set(&obj, &"localImage".into(), &JsValue::FALSE);
                let _ = js_sys::Reflect::set(&obj, &"error".into(), &JsValue::NULL);
                let _ = js_sys::Reflect::set(&obj, &"cache".into(), &JsValue::NULL);
                let _ = js_sys::Reflect::set(&obj, &"prefetch".into(), &JsValue::NULL);
            }
        }
        Ok(obj.into())
    }

    /// E3-T03 dev-mode recorder: the ordered first-touch chunk-access list of this boot as a JSON
    /// array — write it to `boot-profile.json` next to the manifest to enable boot-profile prefetch.
    /// Empty `[]` for a non-chunked boot.
    #[wasm_bindgen(js_name = bootProfile)]
    pub fn boot_profile(&self) -> Result<String, JsError> {
        let inner = self.inner.try_borrow().map_err(|_| reentrant())?;
        Ok(match &inner.fetch {
            Some(s) => s.boot_profile_json(),
            None => "[]".to_string(),
        })
    }
}
