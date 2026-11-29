//! `wasm-vm boot` (E2-T15) — assemble the full `virt` Linux platform and boot an unmodified
//! kernel `Image` + initramfs to an interactive shell.
//!
//! This is the First Light integration path: it wires together every device the earlier
//! Epic-2 tasks built (CLINT, PLIC, 16550 UART, virtio-mmio slots, built-in SBI) exactly as
//! the QEMU `virt` machine does, lays out the boot triple in DRAM
//!
//!   `KERNEL_BASE …Image… | initrd | …gap… | DTB | top-of-DRAM`
//!
//! and enters S-mode at `KERNEL_BASE` with `a0=hartid, a1=DTB` per the ADR-0002 boot
//! contract. Console is bidirectional: guest output (SBI `earlycon=sbi` AND the 16550
//! `ttyS0`) streams to stdout; host stdin feeds the 16550 RX so the busybox shell is
//! interactive. Nothing here is a new device — it is glue over [`wasm_vm_core`].

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
#[cfg(feature = "gpu-trace")]
use std::fmt::Write as _;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::mpsc;

#[cfg(feature = "gpu-trace")]
use serde_json::json;
#[cfg(feature = "gpu-trace")]
use sha2::{Digest, Sha256};

use clap::Args;
use wasm_vm_core::dev::console::ConsoleSink;
use wasm_vm_core::trace::{HashSink, NullSink, TraceSink};
use wasm_vm_core::{Machine, RunOutcome, platform};

use crate::file_backend;

mod agent_proof;

/// E4-T15: an opt-in retirement sink that counts the DYNAMIC share of F/D floating-point
/// instructions in a real guest run, to ground the JIT FP-translation policy decision in a
/// measured number rather than an assertion. Enabled only when `WASM_VM_FP_HISTOGRAM` is set in
/// the environment, so the production boot path (which uses `NullSink`) is untouched.
///
/// The classifier is deliberately INDEPENDENT of `wasm_vm_core::decode` — it inspects the raw
/// retired instruction bits directly (the RISC-V opcode map) so it doubles as the adversarial
/// "recompute the F/D share independently" cross-check (E4-T15 verification §1). It handles both
/// 32-bit and RVC 16-bit encodings (in RV64 the only compressed FP ops are C.FLD/C.FSD/C.FLDSP/
/// C.FSDSP — double load/store).
struct FpShareSink {
    total: u64,
    fp: u64,
    fp_ldst: u64,
    fp_compute: u64,
    opcode7: [u64; 128],
    op_fp_funct7: [u64; 128],
    fma_opcode7: [u64; 128],
    pair_hist: HashMap<(u64, u32), u64>,
    pair_hist_dropped: u64,
    region64: BTreeMap<u64, RegionCounts>,
    region64_dropped: u64,
    hash: HashSink,
}

#[derive(Default)]
struct RegionCounts {
    total: u64,
    fp_compute: u64,
}

impl Default for FpShareSink {
    fn default() -> Self {
        Self {
            total: 0,
            fp: 0,
            fp_ldst: 0,
            fp_compute: 0,
            opcode7: [0; 128],
            op_fp_funct7: [0; 128],
            fma_opcode7: [0; 128],
            pair_hist: HashMap::new(),
            pair_hist_dropped: 0,
            region64: BTreeMap::new(),
            region64_dropped: 0,
            hash: HashSink::default(),
        }
    }
}

impl FpShareSink {
    const MAX_PAIR_HIST: usize = 65_536;
    const MAX_REGION_HIST: usize = 65_536;

    /// `true` iff the raw retired instruction bits are an F/D op. Standard RISC-V opcode map:
    /// 32-bit LOAD-FP(0x07)/STORE-FP(0x27)/MADD(0x43)/MSUB(0x47)/NMSUB(0x4b)/NMADD(0x4f)/
    /// OP-FP(0x53); RVC quadrant-0 funct3=001/101 (C.FLD/C.FSD) and quadrant-2 funct3=001/101
    /// (C.FLDSP/C.FSDSP).
    fn is_fp(raw: u32) -> (bool, bool) {
        // returns (is_fp, is_load_store_fp)
        if raw & 0b11 == 0b11 {
            match raw & 0x7f {
                0x07 | 0x27 => (true, true),                       // LOAD-FP / STORE-FP
                0x43 | 0x47 | 0x4b | 0x4f | 0x53 => (true, false), // MADD/MSUB/NMSUB/NMADD/OP-FP
                _ => (false, false),
            }
        } else {
            let quadrant = raw & 0b11;
            let funct3 = (raw >> 13) & 0b111;
            match (quadrant, funct3) {
                (0b00, 0b001) | (0b00, 0b101) => (true, true), // C.FLD / C.FSD
                (0b10, 0b001) | (0b10, 0b101) => (true, true), // C.FLDSP / C.FSDSP
                _ => (false, false),
            }
        }
    }
}

impl TraceSink for FpShareSink {
    #[inline]
    fn retire(&mut self, r: &wasm_vm_core::trace::TraceRecord) {
        self.hash.retire(r);
        self.total += 1;
        self.opcode7[(r.insn & 0x7f) as usize] += 1;
        if let Some(count) = self.pair_hist.get_mut(&(r.pc, r.insn)) {
            *count += 1;
        } else if self.pair_hist.len() < Self::MAX_PAIR_HIST {
            self.pair_hist.insert((r.pc, r.insn), 1);
        } else {
            self.pair_hist_dropped += 1;
        }
        let (is_fp, is_ldst) = Self::is_fp(r.insn);
        let mut region = if let Some(region) = self.region64.get_mut(&(r.pc & !0x3f)) {
            Some(region)
        } else if self.region64.len() < Self::MAX_REGION_HIST {
            Some(self.region64.entry(r.pc & !0x3f).or_default())
        } else {
            self.region64_dropped += 1;
            None
        };
        if let Some(region) = region.as_deref_mut() {
            region.total += 1;
        }
        if is_fp {
            self.fp += 1;
            if is_ldst {
                self.fp_ldst += 1;
            } else {
                self.fp_compute += 1;
                if let Some(region) = region {
                    region.fp_compute += 1;
                }
                match r.insn & 0x7f {
                    0x53 => self.op_fp_funct7[((r.insn >> 25) & 0x7f) as usize] += 1,
                    0x43 | 0x47 | 0x4b | 0x4f => self.fma_opcode7[(r.insn & 0x7f) as usize] += 1,
                    _ => {}
                }
            }
        }
    }
}

impl FpShareSink {
    fn pair_counts_json(&self, fp_only: bool) -> String {
        let mut pairs: Vec<_> = self
            .pair_hist
            .iter()
            .filter(|((_, insn), _)| !fp_only || Self::is_fp(*insn).0)
            .map(|(&(pc, insn), &count)| (pc, insn, count))
            .collect();
        pairs.sort_by(|a, b| {
            b.2.cmp(&a.2)
                .then_with(|| a.0.cmp(&b.0))
                .then_with(|| a.1.cmp(&b.1))
        });
        let mut out = String::from("[");
        for (index, (pc, insn, count)) in pairs.into_iter().take(32).enumerate() {
            if index != 0 {
                out.push(',');
            }
            out.push_str(&format!(
                "{{\"pc\":\"0x{pc:016x}\",\"insn\":\"0x{insn:08x}\",\"count\":{count}}}"
            ));
        }
        out.push(']');
        out
    }

    fn regions_json(&self) -> String {
        let mut out = String::from("[");
        for (index, (&pc, counts)) in self.region64.iter().enumerate() {
            if index != 0 {
                out.push(',');
            }
            out.push_str(&format!(
                "{{\"pc\":\"0x{pc:016x}\",\"total\":{},\"fp_compute\":{}}}",
                counts.total, counts.fp_compute
            ));
        }
        out.push(']');
        out
    }

    fn sparse_counts(counts: &[u64; 128]) -> String {
        let mut out = String::from("{");
        let mut first = true;
        for (value, count) in counts.iter().enumerate().filter(|(_, count)| **count != 0) {
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str(&format!("\"0x{value:02x}\":{count}"));
        }
        out.push('}');
        out
    }

    fn trace_hash(&self) -> u64 {
        self.hash.hash()
    }

    fn trace_retired(&self) -> u64 {
        self.hash.retired()
    }
}

fn evidence_mode(fp_hist: bool, jit: bool, display_workload: bool) -> (&'static str, bool) {
    if fp_hist {
        ("retirement-records", false)
    } else if jit {
        ("jit-retired-counter-only", true)
    } else if display_workload {
        ("display-retired-counter-only", true)
    } else {
        ("retirement-records", false)
    }
}

/// E5-T16b: native proof sink for the labwc finalist.  The browser presentation sink accounts
/// the same `rect.width * rect.height * 4` T09 bytes; keeping the counter at the core's validated
/// flush boundary prevents a host-side estimate from entering the finalist capture.
#[cfg(feature = "gpu-trace")]
#[derive(Default)]
struct DisplayMetrics {
    uploaded_bytes: u64,
    flushes: u64,
}

#[cfg(feature = "gpu-trace")]
struct DisplaySink {
    metrics: Rc<std::cell::RefCell<DisplayMetrics>>,
}

#[cfg(feature = "gpu-trace")]
impl wasm_vm_core::dev::virtio::gpu::FrameSink for DisplaySink {
    fn tracks_transferred_damage(&self) -> bool {
        true
    }

    fn flush(
        &mut self,
        _scanout: Option<u32>,
        _format: u32,
        rect: wasm_vm_core::dev::virtio::gpu::Rect,
        _resource_width: u32,
        _resource_height: u32,
        _pixels: &[u32],
    ) {
        let bytes = u64::from(rect.width)
            .saturating_mul(u64::from(rect.height))
            .saturating_mul(4);
        let mut metrics = self.metrics.borrow_mut();
        metrics.uploaded_bytes = metrics.uploaded_bytes.saturating_add(bytes);
        metrics.flushes = metrics.flushes.saturating_add(1);
    }

    fn clear(&mut self) {
        let mut metrics = self.metrics.borrow_mut();
        metrics.uploaded_bytes = 0;
        metrics.flushes = 0;
    }
}

#[derive(Args)]
pub struct BootArgs {
    /// Path to the flat kernel `Image` (raw Linux/RISC-V boot binary, not an ELF).
    #[arg(long)]
    pub kernel: PathBuf,
    /// Optional initramfs cpio(.gz) — advertised to the kernel via `/chosen` initrd props.
    #[arg(long)]
    pub initrd: Option<PathBuf>,
    /// Kernel command line (`/chosen/bootargs`).
    #[arg(long, default_value = "console=ttyS0 earlycon=sbi")]
    pub append: String,
    /// Attach a virtio-blk drive: `file=IMG` or `file=IMG,ro` (mmap-backed). The first `--drive`
    /// claims slot 0 (`/dev/vda`); repeat the flag to attach further drives after the reserved
    /// net/rng/keyboard slots (`/dev/vdb`, …) — the E4-T03 bench harness attaches its read-only
    /// overlay this way.
    #[arg(long)]
    pub drive: Vec<String>,
    /// Guest RAM size in MiB (DTB places itself near the top of DRAM).
    #[arg(long, default_value_t = 256)]
    pub ram_mib: usize,
    /// Instruction budget before giving up (exit 102). A full boot is ~hundreds of millions.
    #[arg(long, default_value_t = 4_000_000_000)]
    pub max_instrs: u64,
    /// Instructions per I/O-service quantum (stdin→UART, UART→stdout drain cadence).
    #[arg(long, default_value_t = 200_000)]
    pub quantum: u64,
    /// Retired instructions per CLINT `mtime` tick. Defaults to the historical native divider.
    #[arg(long, default_value_t = 10, value_parser = parse_nonzero_u64)]
    pub icount_divider: u64,
    /// Do not read host stdin (headless boot: prove the dmesg parade, don't drive the shell).
    #[arg(long)]
    pub no_input: bool,
    /// E5-T21b: advertise the deterministic virtio-snd input stream. This selects guest-visible
    /// PCM configuration only; host microphone capture and permission handling are separate.
    #[arg(long)]
    pub enable_mic: bool,
    /// E5-T11c: arm the deterministic serial evdev proof hook. When the guest prints the
    /// echo-proof `WVM_KB_INJECT` marker, inject one KEY_A make frame followed by one break frame.
    #[arg(long)]
    pub keyboard_proof: bool,
    /// Diagnostic only: inject N KEY_A make/break pairs, then KEY_B down as a completion
    /// sentinel. The separately opened guest state fd can observe it without draining the
    /// measured evdev reader. Omit this option to retain the original four-event proof.
    #[arg(long, requires = "keyboard_proof", value_parser = clap::value_parser!(u16).range(1..=512))]
    pub keyboard_proof_burst_pairs: Option<u16>,
    /// On a guest reboot, exit (QEMU `-no-reboot` style) instead of re-booting a fresh machine.
    #[arg(long)]
    pub no_reboot: bool,
    /// E2-T19: trace every virtio-blk request to stderr (`blk: <op> sector=N len=M status=S`)
    /// — for debugging fs corruption or stalls. Requires `--drive`.
    #[arg(long)]
    pub blk_log: bool,
    /// E2-T20: disable the always-on interrupt-storm / WFI-deadlock detectors (overhead A/B).
    #[arg(long)]
    pub no_storm_detect: bool,
    /// Pin the goldfish RTC to this Unix-epoch nanosecond value instead of the host wall clock.
    /// The RTC is the only host-time input to a headless boot, so pinning it makes `--evidence`
    /// digests reproducible run-to-run — the equivalence oracle for interpreter/JIT refactors.
    #[arg(long)]
    pub fixed_rtc_ns: Option<u64>,
    /// E2-T20: print the interrupt/trap counters at exit.
    #[arg(long)]
    pub stats: bool,
    /// E4-T05: enable the predecoded basic-block cache (decode memoization with page-granular
    /// invalidation). Additive and default-off; semantically identical to the legacy path
    /// (proven byte-identical by `predecode_diff`). A perf lever for Phase C measurement.
    #[arg(long)]
    pub block_cache: bool,
    /// E4-T05 Phase C: batch the interrupt/device-sync poll to block boundaries (≤128 instrs)
    /// instead of per-instruction — the CoreMark lever (device sync was 47% of host time per
    /// E4-T02). Requires `--block-cache`. NOT byte-identical to the legacy path by design; timer
    /// latency stays bounded to one block. Default off.
    #[arg(long)]
    pub interrupt_batching: bool,
    /// E4-T29 (NATIVE): attach the wasmtime-backed JIT executor (the reference executor every
    /// jit-runtime test uses) and enable the JIT. Default OFF — with the flag absent NO executor is
    /// constructed and the boot is byte-identical to the interpreter oracle. Turning it on also turns
    /// on the block cache (`set_jit` does) and the block-boundary interrupt poll, matching the proven
    /// test configuration.
    #[arg(long)]
    pub jit: bool,
    /// E4-T29: hotness threshold (executions before a block is nominated for translation). Only
    /// meaningful with `--jit`; unset keeps the core default.
    #[arg(long)]
    pub jit_threshold: Option<u32>,
    /// E4-T18 A/B: with `--jit`, disable direct block→block chaining (chaining defaults ON under
    /// the JIT). The dispatch loop then returns after every compiled block (the E4-T10 behavior),
    /// so `--jit` vs `--jit --no-chain` measures the chaining uplift on the same binary.
    #[arg(long, requires = "jit")]
    pub no_chain: bool,
    /// A/B switch for the turbo run loop, which is on by default whenever `--block-cache
    /// --interrupt-batching` run without `--jit`. With this flag every block goes through the
    /// ordinary batched loop instead. Guest-visible results are identical either way; only host
    /// time differs.
    #[arg(long)]
    pub no_turbo: bool,

    /// E4-T40c3: run the turbo loop's compiled tier — page units under wasmtime — compiling a
    /// physical code page after THRESHOLD block entries into it (default 64). Guest-visible
    /// results are identical with and without; per-instruction evidence is not available while
    /// units run, so `--evidence` records the retired counter and the state digest only.
    #[arg(long, value_name = "THRESHOLD", num_args = 0..=1, default_missing_value = "64")]
    pub page_units: Option<u32>,
    /// Slots in the predecoded block cache (rounded up to a power of two; default 4096). Host
    /// configuration only: results are identical at any size, a larger cache re-decodes less.
    #[arg(long)]
    pub decoded_cache_entries: Option<usize>,
    /// E4-T19 A/B: cap the number of translated blocks packed into one JIT module. `1` forces
    /// one-block-per-module (unbatched); the default executor value is 64. Only meaningful with
    /// `--jit`.
    #[arg(long, requires = "jit", value_parser = parse_positive_usize)]
    pub jit_batch_size: Option<usize>,
    /// E2-T25: emit a boot phase-timing table (wall ms, retired, MIPS per phase) + per-device
    /// MMIO access counts, as pretty text + JSON, when the boot reaches userland (or at exit).
    #[arg(long)]
    pub profile_boot: bool,
    /// E4-T01: sample the hottest guest PCs + attribute host wall-time per subsystem, printed at
    /// exit (of the first boot). Injects a monotonic `Instant` timer read only on cold paths.
    #[arg(long)]
    pub profile: bool,
    /// E4-T01: resolve the hot PC regions to kernel symbols using a `System.map` file
    /// (`<hex addr> <type> <name>` lines). Only meaningful with `--profile`.
    #[arg(long)]
    pub symbols: Option<PathBuf>,
    /// E4-T01: also emit the profile as a machine-readable `PROFILE_HOTPC_JSON` line on stdout.
    #[arg(long)]
    pub profile_json: bool,
    /// E3-T13: attach a virtio-net device (slot 1) with the loopback backend — the guest sees
    /// `eth0` (MAC 52:54:00:12:34:56); transmitted frames echo back with src/dst MAC swapped.
    #[arg(long)]
    pub net: bool,
    /// E3-T14: attach virtio-net (slot 1) backed by the slirp user-mode network stack instead of
    /// loopback — DHCP configures `eth0`, and guest-initiated TCP/UDP is NATed onto real outbound
    /// sockets, with internal DHCP and host-resolver-backed DNS. Takes precedence over `--net`.
    #[arg(long)]
    pub net_slirp: bool,
    /// Attach a virtio-rng entropy device (slot 2) backed by the OS CSPRNG (`getrandom`). The guest
    /// binds it as `/dev/hwrng` and seeds its CRNG from it. Off by default so deterministic boot
    /// evidence is unaffected; turn it on for network/TLS workloads that need prompt entropy.
    #[arg(long)]
    pub virtio_rng: bool,
    /// With `--virtio-rng`, feed the device a fixed seeded byte stream instead of the OS CSPRNG.
    /// This is NOT entropy: use it only to reproduce a run bit-for-bit (equivalence evidence for
    /// a snapshot that was taken with the rng slot present). Never for a guest that makes keys.
    #[arg(long, requires = "virtio_rng")]
    pub virtio_rng_seed: Option<u64>,
    /// Assemble the browser's complete desktop device topology for a shipped resume snapshot:
    /// keyboard, tablet, mouse, sound, GPU, and the ninth-slot agent console. This is opt-in so
    /// ordinary headless CLI boots keep their smaller native topology.
    #[arg(long)]
    pub browser_topology: bool,
    /// DHCP lease advertised by slirp, in seconds. Short values make renewal tests deterministic.
    #[arg(long, default_value_t = wasm_vm_slirp::dhcp::DEFAULT_LEASE_SECS)]
    pub net_slirp_lease_secs: u32,
    /// Link MTU advertised by slirp DHCP option 26.
    #[arg(long, default_value_t = wasm_vm_slirp::dhcp::DEFAULT_MTU)]
    pub net_slirp_mtu: u16,
    /// Host-selected regular file to upload to the guest agent once its private WVFT connection is
    /// ready. Repeat for an ordered queue. The protocol receives only each basename and its bytes.
    #[arg(long, requires = "net_slirp")]
    pub wvft_upload: Vec<PathBuf>,
    /// Host-selected directory that receives guest `vm-download` basenames through WVFT. The guest
    /// cannot escape this root or select any other host path.
    #[arg(long, requires = "net_slirp")]
    pub wvft_download_dir: Option<PathBuf>,
    /// Write compact guest-layer evidence at exit: a rolling digest of every retired instruction,
    /// retired count, and final architectural-state SHA-256. Intended for reopenable verification
    /// of long Linux boots where a full multi-billion-line canonical trace is impractical.
    #[arg(long)]
    pub evidence: Option<PathBuf>,
    /// E5-T23e: run the bounded native end-to-end agent proof and write its JSON report here.
    /// This is a proof harness flag; normal boots do not assemble virtio-console or drive the
    /// guest service unless it is present.
    #[arg(long, value_name = "PATH")]
    pub agent_proof: Option<PathBuf>,
    /// E5-T07a: attach the headless virtio-gpu and write its bounded, used-ring-ordered controlq
    /// trace at exit. Available in the proof build (`--features gpu-trace`); normal boots do not
    /// assemble a display device.
    #[cfg(feature = "gpu-trace")]
    #[arg(long, value_name = "PATH")]
    pub gpu_trace: Option<PathBuf>,
    /// E5-T16b: run the frozen desktop workload against a real labwc/pixman guest.  This is an
    /// opt-in proof mode and requires the feature-gated GPU recorder so the capture can bind its
    /// upload and cursor observations to guest transport state.
    #[cfg(feature = "gpu-trace")]
    #[arg(long)]
    pub display_workload: bool,
    /// E3-T12c4: take a whole-machine resume snapshot (`Machine::save_resume`) the first time the
    /// guest console prints `--snapshot-trigger`, write it to this path, and exit 0. The snapshot
    /// quiesces the virtio-blk in-flight set first (E3-T12c2) and refuses (exit 103, no file) if it
    /// cannot — so it is never torn. Pair with a guest `sync` before the trigger so the `--drive`
    /// file matches the snapshotted page cache; resume the blob into a fresh process with
    /// `--resume-from` against the SAME `--drive`.
    #[arg(long, requires = "snapshot_trigger")]
    pub snapshot_out: Option<PathBuf>,
    /// E3-T12c4: the guest-console marker that triggers `--snapshot-out`. Choose an output-only
    /// string the guest prints (e.g. `echo WVSNAP_NOW`) so the command echo can't self-trigger.
    #[arg(long)]
    pub snapshot_trigger: Option<String>,
    /// E3-T12c4: restore a `--snapshot-out` blob into the assembled machine BEFORE running (instead
    /// of a cold kernel boot). The blob's coherence header is validated against this machine first
    /// (E3-T12c3); reopen the SAME `--drive` image the snapshot was taken against.
    #[arg(long)]
    pub resume_from: Option<PathBuf>,
    /// With `--resume-from`: the coherence `core_hash` (64 hex chars) the blob was stamped with.
    /// A snapshot written with `--snapshot-core-id` (every shipped browser snapshot) is refused
    /// by a machine with the default all-zero identity; this adopts that identity BEFORE the
    /// blob is validated, so the same snapshot can be resumed natively. The guard still runs: a
    /// blob stamped with any other identity is refused.
    #[arg(long, requires = "resume_from")]
    pub resume_core_id: Option<String>,
    /// With `--resume-from`: the coherence `base_image_hash` the blob was stamped with (see
    /// `--resume-core-id`).
    #[arg(long, requires = "resume_from")]
    pub resume_base_id: Option<String>,
    /// E4 boot-snapshot: stamp the snapshot's coherence `core_hash` (64 hex chars → 32 bytes) so the
    /// shipped browser boot-snapshot binds to the matching wasm build. The browser derives the same
    /// value from its crate version; a mismatch makes the coherence guard reject the snapshot (cold
    /// boot fallback). Requires `--snapshot-out`.
    #[arg(long, requires = "snapshot_out")]
    pub snapshot_core_id: Option<String>,
    /// E4 boot-snapshot: stamp the snapshot's coherence `base_image_hash` (64 hex chars → 32 bytes),
    /// binding it to a specific kernel+initramfs pair. Requires `--snapshot-out`.
    #[arg(long, requires = "snapshot_out")]
    pub snapshot_base_id: Option<String>,
}

/// Decode exactly 32 bytes from a 64-char lowercase/uppercase hex string (the snapshot identity
/// stamp). Returns a clear message on any malformed input.
fn parse_positive_usize(value: &str) -> Result<usize, String> {
    let parsed = value
        .parse::<usize>()
        .map_err(|e| format!("expected a positive integer: {e}"))?;
    if parsed == 0 {
        return Err("expected a positive integer, got 0".to_string());
    }
    Ok(parsed)
}

fn parse_nonzero_u64(value: &str) -> Result<u64, String> {
    let parsed = value
        .parse::<u64>()
        .map_err(|e| format!("expected a nonzero integer: {e}"))?;
    if parsed == 0 {
        return Err("expected a nonzero integer, got 0".to_string());
    }
    Ok(parsed)
}

fn parse_id32(hex: &str) -> Result<[u8; 32], String> {
    let hex = hex.trim();
    if hex.len() != 64 {
        return Err(format!("expected 64 hex chars, got {}", hex.len()));
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16)
            .map_err(|e| format!("bad hex at byte {i}: {e}"))?;
    }
    Ok(out)
}

/// Guest console → this process's stdout. Shared with the SBI console channel; a closed pipe
/// latches `broken` and silently stops (never a panic/backtrace).
#[derive(Clone)]
struct SharedStdout {
    out: Rc<io::Stdout>,
    broken: Rc<Cell<bool>>,
}

impl SharedStdout {
    fn write_bytes(&self, bytes: &[u8]) {
        if self.broken.get() || bytes.is_empty() {
            return;
        }
        let mut out = self.out.lock();
        // FLUSH after every write: `io::Stdout` is a LineWriter, so an un-newline-terminated
        // write — the shell prompt `~ # `, a `read`-blocked partial line — otherwise sits in
        // the buffer invisibly until the next '\n'. An interactive console must show each
        // byte as it is produced. The guest prints little, so per-write flush is cheap.
        if out.write_all(bytes).and_then(|()| out.flush()).is_err() {
            self.broken.set(true);
        }
    }
}

impl ConsoleSink for SharedStdout {
    fn put_byte(&mut self, b: u8) {
        self.write_bytes(&[b]);
    }
}

/// E2-T16: the host wall clock for the RTC — `SystemTime` nanoseconds since the Unix epoch.
/// Lives in the CLI (not `crates/core`) because core bans host time sources for determinism.
/// A clock before 1970 (unrepresentable) reads back as 0.
struct SystemClock;

impl wasm_vm_core::dev::rtc::WallClock for SystemClock {
    fn now_ns(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0)
    }
}

/// A constant RTC for reproducible boots (`--fixed-rtc-ns`).
struct FixedClock(u64);

impl wasm_vm_core::dev::rtc::WallClock for FixedClock {
    fn now_ns(&self) -> u64 {
        self.0
    }
}

/// E4-T01: the monotonic host timer the profiler samples on its cold paths. `Instant`-based (unlike
/// the epoch `SystemClock`), so the elapsed-nanosecond deltas the profiler brackets are non-decreasing.
/// Lives in the CLI because core bans host time sources for determinism.
struct MonotonicTimer {
    start: std::time::Instant,
}

impl MonotonicTimer {
    fn new() -> Self {
        Self {
            start: std::time::Instant::now(),
        }
    }
}

impl wasm_vm_core::prof::HostTimer for MonotonicTimer {
    fn now_ns(&self) -> u64 {
        self.start.elapsed().as_nanos() as u64
    }
}

/// E5-T19d: use the same monotonic source for native virtio-snd pacing. The sink remains
/// host-independent here until the CLI grows an explicit capture/output policy; tests inject the
/// native WavSink through `Machine::enable_virtio_snd_with_audio`.
impl wasm_vm_core::dev::virtio::snd::AudioClock for MonotonicTimer {
    fn now_ns(&self) -> u64 {
        self.start.elapsed().as_nanos() as u64
    }
}

/// E4-T01: parse a `System.map` (`<hex addr> <type> <name>` lines) into an address-sorted symbol
/// table for resolving hot PCs. Malformed lines are skipped (never a panic).
fn parse_system_map(path: &Path) -> std::io::Result<Vec<(u64, String)>> {
    let text = std::fs::read_to_string(path)?;
    let mut syms: Vec<(u64, String)> = text
        .lines()
        .filter_map(|line| {
            let mut it = line.split_whitespace();
            let addr = u64::from_str_radix(it.next()?, 16).ok()?;
            let _type = it.next()?; // symbol type letter (T/t/D/…) — unused
            let name = it.next()?;
            Some((addr, name.to_string()))
        })
        .collect();
    syms.sort_by_key(|(addr, _)| *addr);
    Ok(syms)
}

/// The symbol whose address is the greatest `<= pc` (nearest-preceding lookup over the sorted table).
fn symbolize(syms: &[(u64, String)], pc: u64) -> Option<&str> {
    let idx = syms.partition_point(|(addr, _)| *addr <= pc);
    (idx > 0).then(|| syms[idx - 1].1.as_str())
}

/// E3-T12c4: watches the guest console stream for the `--snapshot-trigger` marker and, on its FIRST
/// sighting, takes a whole-machine `save_resume` snapshot to `out`. Split-across-quanta safe (keeps a
/// short rolling tail like [`BootProfiler`]). `fired` once the blob is written; `refused` carries the
/// typed reason if the snapshot could not be taken (a non-quiesced machine) or the file write failed —
/// in which case NO blob exists and the boot exits non-zero rather than emit a torn snapshot.
struct SnapshotOnMarker {
    trigger: String,
    out: PathBuf,
    tail: String,
    fired: bool,
    refused: Option<String>,
    /// Snapshot preparation only: `WASM_VM_PREP_TABLET_CLICK=MARKER@X,Y` injects one virtio-tablet
    /// left click at output pixel (X,Y) of a 1280x800 display each time MARKER is printed, so a
    /// prepared desktop has already handled a real pointer device event (see
    /// tools/image/prepare-omarchy-responsive-cold.mjs). Unset: no behaviour change.
    tablet_click: Option<(String, i32, i32)>,
    click_tail: String,
}

/// Parse `MARKER@X,Y` (pixels on the 1280x800 Omarchy output) into the marker and absolute axes.
fn parse_tablet_click(spec: &str) -> Option<(String, i32, i32)> {
    let (marker, at) = spec.rsplit_once('@')?;
    let (x, y) = at.split_once(',')?;
    let (x, y): (u32, u32) = (x.parse().ok()?, y.parse().ok()?);
    if marker.is_empty() || x >= 1280 || y >= 800 {
        return None;
    }
    let axis = |pixels: u32, extent: u32| {
        ((u64::from(pixels) * 32_767 + u64::from(extent / 2)) / u64::from(extent)) as i32
    };
    Some((marker.to_string(), axis(x, 1280), axis(y, 800)))
}

impl SnapshotOnMarker {
    fn new(trigger: String, out: PathBuf) -> Self {
        let tablet_click = std::env::var("WASM_VM_PREP_TABLET_CLICK").ok().map(|spec| {
            parse_tablet_click(&spec).unwrap_or_else(|| {
                panic!("WASM_VM_PREP_TABLET_CLICK must be MARKER@X,Y, got {spec:?}")
            })
        });
        Self {
            trigger,
            out,
            tail: String::new(),
            fired: false,
            refused: None,
            tablet_click,
            click_tail: String::new(),
        }
    }

    fn feed_tablet_click(&mut self, out: &[u8], m: &mut Machine) {
        use wasm_vm_core::dev::virtio::input::{EV_ABS, EV_KEY, pointer};
        let Some((marker, x, y)) = self.tablet_click.clone() else {
            return;
        };
        self.click_tail.push_str(&String::from_utf8_lossy(out));
        while let Some(at) = self.click_tail.find(&marker) {
            self.click_tail.drain(..at + marker.len());
            let Some(tablet) = m.tablet_input() else {
                eprintln!(
                    "wasm-vm: WASM_VM_PREP_TABLET_CLICK needs --browser-topology (no virtio tablet)"
                );
                return;
            };
            let mut input = tablet.borrow_mut();
            let mut accepted = input.inject_event(EV_ABS, pointer::ABS_X, x);
            accepted &= input.inject_event(EV_ABS, pointer::ABS_Y, y);
            input.sync();
            accepted &= input.inject_event(EV_KEY, pointer::BTN_LEFT, 1);
            input.sync();
            accepted &= input.inject_event(EV_KEY, pointer::BTN_LEFT, 0);
            input.sync();
            eprintln!("wasm-vm: prep tablet click at ({x},{y}) accepted={accepted}");
        }
        if self.click_tail.len() > 512 {
            let mut cut = self.click_tail.len() - 256;
            while cut < self.click_tail.len() && !self.click_tail.is_char_boundary(cut) {
                cut += 1;
            }
            self.click_tail = self.click_tail.split_off(cut);
        }
    }

    /// Feed one quantum's console output; if the trigger is seen (and not already fired/refused),
    /// snapshot the machine to `out`. Returns true when the boot should STOP (snapshot taken, or an
    /// unrecoverable refusal). The machine is passed `&mut` because `save_resume` quiesces first.
    fn feed(&mut self, out: &[u8], m: &mut Machine) -> bool {
        if self.fired || self.refused.is_some() {
            return false;
        }
        self.feed_tablet_click(out, m);
        self.tail.push_str(&String::from_utf8_lossy(out));
        if self.tail.contains(&self.trigger) {
            match m.save_resume() {
                Ok(blob) => match std::fs::write(&self.out, &blob) {
                    Ok(()) => {
                        eprintln!(
                            "wasm-vm: snapshot ({} bytes) written to {} at trigger {:?}",
                            blob.len(),
                            self.out.display(),
                            self.trigger
                        );
                        self.fired = true;
                    }
                    Err(e) => {
                        self.refused = Some(format!("cannot write {}: {e}", self.out.display()));
                    }
                },
                Err(e) => {
                    // A non-quiesced machine (a parked in-flight request that would not drain) is a
                    // typed refusal — never a torn blob (E3-T12c2).
                    self.refused = Some(format!("save_resume refused: {e:?}"));
                }
            }
            return true;
        }
        // Bounded tail: keep enough that a marker split across quanta still matches.
        if self.tail.len() > 512 {
            let mut cut = self.tail.len() - 256;
            while cut < self.tail.len() && !self.tail.is_char_boundary(cut) {
                cut += 1;
            }
            self.tail = self.tail.split_off(cut);
        }
        false
    }
}

/// E4-T29: print the JIT activity summary to stderr after a `--jit` run. Sources every number from
/// the accessors the `Machine`/executor already expose (discovery, chaining, cache/eviction stats),
/// so it works for the CLI-integrated executor exactly as it does in the jit-runtime tests. `jit_active`
/// being false here means the flag was set but discovery/executor never armed — surfaced explicitly so
/// a silent no-op JIT boot can't masquerade as a real one.
pub fn print_jit_stats(m: &Machine) {
    let d = m.discovery_stats();
    let chain = m.chain_stats();
    let cache = m.jit_cache_stats();
    let pause = m.prof_report(0, 0).jit_pause;
    let (modules, est_bytes) = m.jit_registry();
    let (executed, retired_via_jit) = m
        .executor()
        .map(|e| (e.executed_blocks(), e.retired_via_jit()))
        .unwrap_or((0, 0));
    let compiled = m.executor().map(|e| e.compiled_count()).unwrap_or(0);
    eprintln!("=== E4-T29 JIT summary ===");
    eprintln!(
        "jit_active={}  blocks_compiled={}  blocks_executed={}  retired_via_jit={}",
        m.jit_active(),
        compiled,
        executed,
        retired_via_jit,
    );
    eprintln!(
        "discovery: nominated={} deduped={} excluded={} dropped_stale={} dropped_overflow={} queue_hwm={}",
        d.nominated, d.deduped, d.excluded, d.dropped_stale, d.dropped_overflow, d.queue_hwm,
    );
    eprintln!(
        "chaining: links_made={} links_cut={} dispatch_entries={} max_chain_depth={} links_followed={}",
        chain.links_made,
        chain.links_cut,
        chain.dispatch_entries,
        chain.max_chain_depth,
        chain.total_links_followed(),
    );
    eprintln!(
        "cache: modules={} est_bytes={} installs={} retranslations={} evictions={} flushes={} generation={}",
        modules,
        est_bytes,
        cache.installs,
        cache.retranslations,
        cache.evictions,
        cache.flushes,
        cache.generation,
    );
    eprintln!(
        "jit_pause: samples={} sum_ns={} max_ns={} over_target={}",
        pause.count, pause.sum_ns, pause.max_ns, pause.over_target,
    );
    // JIT coverage: the share of all retired guest instructions that executed in compiled code,
    // and why the rest did not (translations by outcome + the first-untranslated-op histogram).
    let retired_total = m.irq_stats().retired;
    let coverage_pct = if retired_total == 0 {
        0.0
    } else {
        100.0 * retired_via_jit as f64 / retired_total as f64
    };
    let tc = m
        .executor()
        .map(|e| e.translation_coverage())
        .unwrap_or_default();
    eprintln!(
        "coverage: retired_via_jit={retired_via_jit} retired_total={retired_total} jit_pct={coverage_pct:.2}%  translations: full={} partial={} rejected={} partial_exits={}",
        tc.full_blocks, tc.partial_blocks, tc.rejected_blocks, tc.partial_exits,
    );
    let first: Vec<String> = tc
        .first_unsupported
        .iter()
        .take(16)
        .map(|(name, count)| format!("{name}={count}"))
        .collect();
    eprintln!("first_untranslated_op: {}", first.join(" "));
    eprintln!(
        "partial_resume: rebuilds={} failures={}",
        m.jit_partial_resume_rebuilds(),
        m.jit_partial_resume_failures(),
    );
    // Machine-readable one-liner for the bench harness / CI to scrape.
    eprintln!(
        "JIT_STATS_JSON {{\"blocks_compiled\":{},\"blocks_executed\":{},\"retired_via_jit\":{},\"retired_total\":{},\"blocks_full\":{},\"blocks_partial\":{},\"blocks_rejected\":{},\"partial_exits\":{},\"links_made\":{},\"dispatch_entries\":{},\"installs\":{},\"evictions\":{},\"jit_pause_count\":{},\"jit_pause_sum_ns\":{},\"jit_pause_max_ns\":{},\"jit_pause_over_target\":{}}}",
        compiled,
        executed,
        retired_via_jit,
        retired_total,
        tc.full_blocks,
        tc.partial_blocks,
        tc.rejected_blocks,
        tc.partial_exits,
        chain.links_made,
        chain.dispatch_entries,
        cache.installs,
        cache.evictions,
        pause.count,
        pause.sum_ns,
        pause.max_ns,
        pause.over_target,
    );
}

pub fn boot(a: BootArgs) -> ExitCode {
    let kernel = match std::fs::read(&a.kernel) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("wasm-vm: cannot read kernel {}: {e}", a.kernel.display());
            return ExitCode::from(2);
        }
    };
    let initrd = match &a.initrd {
        Some(p) => match std::fs::read(p) {
            Ok(b) => Some(b),
            Err(e) => {
                eprintln!("wasm-vm: cannot read initrd {}: {e}", p.display());
                return ExitCode::from(2);
            }
        },
        None => None,
    };

    // E2-T19 critic advisory: --blk-log without --drive can't trace anything (no blk device).
    if a.blk_log && a.drive.is_empty() {
        eprintln!("wasm-vm: --blk-log has no effect without --drive (no virtio-blk device)");
    }

    // Console + stdin reader are created ONCE and shared across reboots; only the Machine (RAM
    // + devices) is rebuilt fresh each boot. The `--drive` file is re-opened per boot, so block
    // state persists across reboot (documented) while RAM does not.
    let console = SharedStdout {
        out: Rc::new(io::stdout()),
        broken: Rc::new(Cell::new(false)),
    };
    let stdin_rx = (!a.no_input).then(spawn_stdin_reader);
    let mut pending: std::collections::VecDeque<u8> = std::collections::VecDeque::new();

    // E2-T25: a boot profiler covering the FIRST boot (the baseline). Reboots are not profiled.
    let mut profiler = a.profile_boot.then(BootProfiler::new);
    // E3-T12c4: arm the snapshot-on-marker watcher (requires --snapshot-trigger, enforced by clap).
    let mut snap = match (&a.snapshot_out, &a.snapshot_trigger) {
        (Some(out), Some(trigger)) => Some(SnapshotOnMarker::new(trigger.clone(), out.clone())),
        _ => None,
    };
    let mut keyboard_proof = a
        .keyboard_proof
        .then(|| KeyboardProof::new(a.keyboard_proof_burst_pairs));
    #[cfg(feature = "gpu-trace")]
    if a.display_workload && a.gpu_trace.is_none() {
        eprintln!("wasm-vm: --display-workload requires --gpu-trace");
        return ExitCode::from(2);
    }

    let mut boot_num = 0u32;
    loop {
        boot_num += 1;
        if boot_num > 1 {
            eprintln!("wasm-vm: --- reboot #{} ---", boot_num - 1);
        }
        let (mut m, uart, agent_state, _gpu_state, _display_metrics) =
            match assemble(&a, &kernel, &initrd, &console) {
                Ok(v) => v,
                Err(code) => return code,
            };
        #[cfg(feature = "gpu-trace")]
        let mut display_workload = if a.display_workload {
            let Some(metrics) = _display_metrics else {
                eprintln!("wasm-vm: display workload metrics were not assembled");
                return ExitCode::from(2);
            };
            match DisplayWorkload::new(metrics, _gpu_state.clone(), &m) {
                Ok(workload) => Some(workload),
                Err(error) => {
                    eprintln!("wasm-vm: cannot arm display workload: {error}");
                    return ExitCode::from(2);
                }
            }
        } else {
            None
        };
        #[cfg(not(feature = "gpu-trace"))]
        let mut display_workload: Option<DisplayWorkload> = None;
        let mut agent_proof = agent_state.map(|state| {
            agent_proof::AgentProof::new(
                state,
                a.agent_proof
                    .as_ref()
                    .expect("agent proof state requires an output path")
                    .clone(),
            )
        });
        // E3-T12c4: restore a snapshot into the freshly-assembled machine BEFORE running — the
        // coherence header is validated first (E3-T12c3); RAM/CPU/CLINT/virtio transport are
        // overwritten from the blob (the cold kernel placement above is discarded, intentionally).
        if boot_num == 1
            && a.resume_from.is_some()
            && (a.resume_core_id.is_some() || a.resume_base_id.is_some())
        {
            let mut ids = [[0u8; 32]; 2];
            for (slot, (flag, value)) in ids.iter_mut().zip([
                ("--resume-core-id", &a.resume_core_id),
                ("--resume-base-id", &a.resume_base_id),
            ]) {
                if let Some(hex) = value {
                    match parse_id32(hex) {
                        Ok(id) => *slot = id,
                        Err(e) => {
                            eprintln!("wasm-vm: bad {flag}: {e}");
                            return ExitCode::from(2);
                        }
                    }
                }
            }
            m.set_snapshot_identity(ids[0], ids[1]);
        }
        if boot_num == 1
            && let Some(path) = &a.resume_from
        {
            let blob = match std::fs::read(path) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("wasm-vm: cannot read resume blob {}: {e}", path.display());
                    return ExitCode::from(2);
                }
            };
            if let Err(e) = m.load_resume(&blob) {
                eprintln!("wasm-vm: resume refused ({e:?}) — {}", path.display());
                return ExitCode::from(103);
            }
            eprintln!(
                "wasm-vm: resumed {} bytes from {} — continuing guest",
                blob.len(),
                path.display()
            );
        }
        // E4-T40c3: the compiled tier, once the machine's buffers are where they will stay.
        if let Some(threshold) = a.page_units {
            match jit_runtime::page_units::WasmtimePageUnits::new() {
                Ok(host) => {
                    let base = host.base();
                    if m.turbo_layout(base).is_none() {
                        eprintln!("wasm-vm: --page-units: the machine is not in the unit arena");
                        return ExitCode::from(2);
                    }
                    // In the arena: units read the machine's frame → unit table (E4-T40c6).
                    jit_runtime::page_units::in_arena(|| {
                        m.set_page_unit_host(Some(Box::new(host)), threshold, base)
                    });
                }
                Err(e) => {
                    eprintln!("wasm-vm: --page-units: {e}");
                    return ExitCode::from(2);
                }
            }
        }
        // E4 boot-snapshot: stamp the coherence identity BEFORE the snapshot watcher can fire, so the
        // written blob's header binds to the intended build (`--snapshot-core-id`) and kernel+initramfs
        // (`--snapshot-base-id`). Off these flags the machine keeps its default all-zero identity (the
        // proven E3-T12c round-trip). clap already gates both on `--snapshot-out`.
        if a.snapshot_core_id.is_some() || a.snapshot_base_id.is_some() {
            let core = match &a.snapshot_core_id {
                Some(h) => match parse_id32(h) {
                    Ok(v) => v,
                    Err(e) => {
                        eprintln!("wasm-vm: bad --snapshot-core-id: {e}");
                        return ExitCode::from(2);
                    }
                },
                None => [0u8; 32],
            };
            let base = match &a.snapshot_base_id {
                Some(h) => match parse_id32(h) {
                    Ok(v) => v,
                    Err(e) => {
                        eprintln!("wasm-vm: bad --snapshot-base-id: {e}");
                        return ExitCode::from(2);
                    }
                },
                None => [0u8; 32],
            };
            m.set_snapshot_identity(core, base);
        }
        // E4-T15: opt-in FP-share measurement. When WASM_VM_FP_HISTOGRAM is set, run the boot under
        // the counting sink and emit FP_SHARE_JSON — the dynamic F/D instruction share that grounds
        // the JIT FP-translation policy. Off by default (production path uses NullSink below).
        let fp_hist = std::env::var("WASM_VM_FP_HISTOGRAM").is_ok();
        let mut hash = HashSink::new();
        let mut fp_trace_hash = None;
        let mut fp_trace_retired = None;
        let outcome = if fp_hist {
            let mut fp = FpShareSink::default();
            let o = run_machine(
                &a,
                &mut m,
                &uart,
                &console,
                stdin_rx.as_ref(),
                &mut pending,
                profiler.as_mut().filter(|_| boot_num == 1),
                snap.as_mut(),
                keyboard_proof.as_mut(),
                agent_proof.as_mut(),
                display_workload.as_mut(),
                &mut fp,
            );
            let pct = if fp.total == 0 {
                0.0
            } else {
                100.0 * fp.fp as f64 / fp.total as f64
            };
            fp_trace_hash = Some(fp.trace_hash());
            fp_trace_retired = Some(fp.trace_retired());
            eprintln!(
                "FP_SHARE_JSON {{\"total_retired\":{},\"fp\":{},\"fp_ldst\":{},\"fp_compute\":{},\"fp_pct\":{:.6},\"trace_fnv64\":\"{:016x}\",\"trace_retired\":{},\"opcode7\":{},\"op_fp_funct7\":{},\"fma_opcode7\":{},\"pair_hist_distinct\":{},\"pair_hist_dropped\":{},\"pc_insn_top32\":{},\"fp_pc_insn_top32\":{},\"fp_region64_distinct\":{},\"fp_region64_dropped\":{},\"fp_region64\":{}}}",
                fp.total,
                fp.fp,
                fp.fp_ldst,
                fp.fp_compute,
                pct,
                fp.trace_hash(),
                fp.trace_retired(),
                FpShareSink::sparse_counts(&fp.opcode7),
                FpShareSink::sparse_counts(&fp.op_fp_funct7),
                FpShareSink::sparse_counts(&fp.fma_opcode7),
                fp.pair_hist.len(),
                fp.pair_hist_dropped,
                fp.pair_counts_json(false),
                fp.pair_counts_json(true),
                fp.region64.len(),
                fp.region64_dropped,
                fp.regions_json()
            );
            o
        } else if a.evidence.is_some() {
            // A concrete retirement sink deliberately keeps the interpreter path active: the
            // compiled-block executor cannot reconstruct one TraceRecord per JIT-retired
            // instruction. The FP diagnostic is the exception in reporting terms: it explicitly
            // requests that record sink, so its hash/count are record-based even when --jit is
            // also supplied. The display workload remains counter-only.
            #[cfg(feature = "gpu-trace")]
            let counter_only_evidence =
                !fp_hist && (a.jit || a.display_workload || a.page_units.is_some());
            #[cfg(not(feature = "gpu-trace"))]
            let counter_only_evidence = !fp_hist && (a.jit || a.page_units.is_some());
            if counter_only_evidence {
                let mut jit_evidence = NullSink;
                run_machine(
                    &a,
                    &mut m,
                    &uart,
                    &console,
                    stdin_rx.as_ref(),
                    &mut pending,
                    profiler.as_mut().filter(|_| boot_num == 1),
                    snap.as_mut(),
                    keyboard_proof.as_mut(),
                    agent_proof.as_mut(),
                    display_workload.as_mut(),
                    &mut jit_evidence,
                )
            } else {
                run_machine(
                    &a,
                    &mut m,
                    &uart,
                    &console,
                    stdin_rx.as_ref(),
                    &mut pending,
                    profiler.as_mut().filter(|_| boot_num == 1),
                    snap.as_mut(),
                    keyboard_proof.as_mut(),
                    agent_proof.as_mut(),
                    display_workload.as_mut(),
                    &mut hash,
                )
            }
        } else {
            let mut null = NullSink;
            run_machine(
                &a,
                &mut m,
                &uart,
                &console,
                stdin_rx.as_ref(),
                &mut pending,
                profiler.as_mut().filter(|_| boot_num == 1),
                snap.as_mut(),
                keyboard_proof.as_mut(),
                agent_proof.as_mut(),
                display_workload.as_mut(),
                &mut null,
            )
        };
        #[cfg(feature = "gpu-trace")]
        if let (Some(path), Some(state)) = (&a.gpu_trace, _gpu_state.as_ref())
            && let Err(e) = write_gpu_trace(path, state)
        {
            eprintln!("wasm-vm: cannot write GPU trace {}: {e}", path.display());
            return ExitCode::from(74);
        }
        // Final drain before we act on the outcome.
        let out = uart.borrow_mut().take_output();
        console.write_bytes(&out);
        #[cfg(feature = "gpu-trace")]
        if a.display_workload
            && let Some(workload) = display_workload.as_ref()
        {
            if let Some(error) = workload.error() {
                eprintln!("wasm-vm: display workload failed: {error}");
                return ExitCode::from(1);
            }
            if !workload.is_complete() {
                eprintln!(
                    "wasm-vm: display workload stopped after {}/{} phase markers",
                    workload.next_phase,
                    DisplayWorkload::MARKERS.len()
                );
                return ExitCode::from(1);
            }
            match serde_json::to_string(&workload.capture()) {
                Ok(capture) => eprintln!("{}_CAPTURE_JSON {capture}", workload.marker_prefix),
                Err(error) => {
                    eprintln!("wasm-vm: cannot serialize display capture: {error}");
                    return ExitCode::from(74);
                }
            }
        }
        // E3-T12c4: the snapshot-on-marker watcher stopped the run — resolve it BEFORE the normal
        // outcome match. A written blob is a clean exit (0); a refusal (non-quiesced machine or a
        // failed write, so NO blob exists) exits non-zero rather than pretend a snapshot was taken.
        if let Some(s) = snap.as_ref() {
            if let Some(err) = &s.refused {
                eprintln!("wasm-vm: {err}");
                return ExitCode::from(103);
            }
            if s.fired {
                eprintln!("wasm-vm: snapshot complete — exiting");
                return ExitCode::SUCCESS;
            }
        }
        if boot_num == 1
            && let Some(p) = profiler.as_ref()
        {
            p.report(&m.bus_mut().device_hits(), m.irq_stats().retired);
        }
        if a.stats {
            eprint!("{}", m.stats_dump()); // E2-T20
        }
        // Turbo run-loop diagnostics (host-side counters; not part of any digest).
        if a.stats || a.jit || a.block_cache {
            let t = m.turbo_stats();
            let retired = t.inline_ops + t.slow_ops;
            eprintln!(
                "turbo: enabled={} entries={} blocks={} inline_ops={} slow_ops={} ops_per_entry={:.1} page_visits={} ops_per_page_visit={:.1} exits: horizon={} budget={} boundary={} trap={}",
                m.turbo(),
                t.entries,
                t.blocks,
                t.inline_ops,
                t.slow_ops,
                if t.entries == 0 {
                    0.0
                } else {
                    retired as f64 / t.entries as f64
                },
                t.page_visits,
                if t.page_visits == 0 {
                    0.0
                } else {
                    retired as f64 / t.page_visits as f64
                },
                t.exit_horizon,
                t.exit_budget,
                t.exit_boundary,
                t.exit_trap,
            );
            if let Some(u) = m.page_unit_stats() {
                eprintln!(
                    "page units: compiled={} declined={} invalidated={} calls={} retired={} share={:.1}% chains={} resets={} exits: boundary={} bail={} code_write={} empty={}",
                    u.compiled,
                    u.declined,
                    u.invalidated,
                    u.calls,
                    u.retired,
                    if retired == 0 {
                        0.0
                    } else {
                        100.0 * u.retired as f64 / retired as f64
                    },
                    u.chains,
                    u.resets,
                    u.exit_boundary,
                    u.exit_bail,
                    u.exit_code_write,
                    u.empty,
                );
            }
            // Decoded-cache diagnostics: how many block entries reused a resident block and how
            // many had to decode one (host-side counters; they vary with the cache size while
            // every digest stays the same).
            let (entry_hits, builds) = m.block_cache_entry_stats();
            eprintln!(
                "block cache: entries={} entry_hits={} builds={}",
                m.decoded_cache_entries(),
                entry_hits,
                builds,
            );
        }
        // E4-T29: JIT activity summary at exit (blocks compiled/executed, chaining, cache/eviction).
        if a.jit {
            print_jit_stats(&m);
        }
        // E4-T01: the hot-PC + subsystem-time report for the first boot. `total_ns` is the wall span
        // the machine measured around its own run; CPU-interp is derived from it by subtraction.
        if boot_num == 1 && a.profile {
            let report = m.prof_report(m.prof_total_ns(), 10);
            eprint!("{}", report.to_text());
            if let Some(path) = &a.symbols {
                match parse_system_map(path) {
                    Ok(syms) => {
                        eprintln!("E4-T01 hot symbols (nearest preceding):");
                        for r in &report.top_regions {
                            let name = symbolize(&syms, r.phys_pc).unwrap_or("<unknown>");
                            eprintln!("  {:>6.2}%  0x{:016x}  {name}", r.pct, r.phys_pc);
                        }
                    }
                    Err(e) => eprintln!("wasm-vm: cannot read --symbols {}: {e}", path.display()),
                }
            }
            if a.profile_json {
                println!("PROFILE_HOTPC_JSON {}", report.to_json());
            }
        }
        if let Some(path) = &a.evidence {
            #[cfg(feature = "gpu-trace")]
            let display_workload_enabled = a.display_workload;
            #[cfg(not(feature = "gpu-trace"))]
            let display_workload_enabled = false;
            let (evidence_mode, counter_only_evidence) = if a.page_units.is_some() && !fp_hist {
                ("page-units-retired-counter-only", true)
            } else {
                evidence_mode(fp_hist, a.jit, display_workload_enabled)
            };
            let evidence_retired = if counter_only_evidence {
                m.irq_stats().retired
            } else {
                fp_trace_retired.unwrap_or_else(|| hash.retired())
            };
            let evidence = format!(
                "wasm-vm boot evidence v1\ntrace fnv64={:016x}\ntrace retired={}\ntrace mode={evidence_mode}\n{}\noutcome={outcome:?}\n",
                fp_trace_hash.unwrap_or_else(|| hash.hash()),
                evidence_retired,
                m.snapshot().state_sha256_line(),
            );
            if let Err(e) = std::fs::write(path, evidence) {
                eprintln!(
                    "wasm-vm: cannot write boot evidence {}: {e}",
                    path.display()
                );
                return ExitCode::from(74);
            }
        }

        if let Some(proof) = agent_proof.as_mut()
            && !proof.finish(&outcome)
        {
            return ExitCode::from(1);
        }

        if a.keyboard_proof && keyboard_proof.as_ref().is_some_and(|proof| !proof.injected) {
            eprintln!("wasm-vm: keyboard proof ended before the WVM_KB_INJECT marker was observed");
            return ExitCode::from(1);
        }

        match outcome {
            RunOutcome::Reset(wasm_vm_core::ExitReason::Reboot) if !a.no_reboot => {
                eprintln!("wasm-vm: guest requested reboot — restarting");
                continue; // fresh machine, same backends
            }
            RunOutcome::Reset(wasm_vm_core::ExitReason::Reboot) => {
                eprintln!("wasm-vm: guest requested reboot (--no-reboot: exiting)");
                return ExitCode::SUCCESS;
            }
            RunOutcome::Reset(wasm_vm_core::ExitReason::PowerOff) => {
                eprintln!("wasm-vm: guest powered off");
                return ExitCode::SUCCESS;
            }
            RunOutcome::Reset(wasm_vm_core::ExitReason::Fail(c)) => {
                eprintln!("wasm-vm: guest signalled failure (code {c})");
                return ExitCode::from((c & 0xff) as u8);
            }
            RunOutcome::Exited(code) => {
                eprintln!("wasm-vm: guest exited {code}");
                return ExitCode::from((code & 0xff) as u8);
            }
            RunOutcome::Trapped(t) => {
                eprintln!(
                    "wasm-vm: unhandled trap {:?} (tval={:#x}, pc={:#x}) — boot aborted",
                    t.cause,
                    t.tval,
                    m.hart().regs.pc,
                );
                return ExitCode::from(101);
            }
            RunOutcome::SessionStopped(error) => {
                eprintln!("wasm-vm: session stopped: {error:?}");
                return ExitCode::from(104);
            }
            RunOutcome::MaxInstrs => {
                // A profiled boot stops itself at the userland marker (also a MaxInstrs return);
                // don't mislabel that as hitting the budget (critic C3).
                if profiler.as_ref().is_some_and(|p| p.done) {
                    eprintln!("wasm-vm: profile complete (stopped at userland marker)");
                    return ExitCode::SUCCESS;
                }
                eprintln!("wasm-vm: reached --max-instrs {}", a.max_instrs);
                return ExitCode::from(102);
            }
        }
    }
}

/// Build a fresh machine for one boot: RAM + all devices + the boot triple in DRAM, entered at
/// the ADR-0002 contract. Returns the machine and the UART handle, or an `ExitCode` for a fatal
/// setup error. Called once per boot (reboot rebuilds from scratch → devices reset, RAM zeroed).
/// Parse one `--drive` spec (`file=IMG` or `file=IMG,ro`) and open its file backend. Returns the
/// boxed backend, or an `ExitCode` (2) after printing a diagnostic — the same failure shape the
/// single-drive path used before E4-T03 made `--drive` repeatable.
fn open_drive_backend(spec: &str) -> Result<Box<dyn wasm_vm_core::block::BlockBackend>, ExitCode> {
    let (path, ro) = match spec.strip_suffix(",ro") {
        Some(rest) => (rest, true),
        None => (spec, false),
    };
    let Some(path) = path.strip_prefix("file=") else {
        eprintln!("wasm-vm: --drive expects file=IMG[,ro]");
        return Err(ExitCode::from(2));
    };
    let opened = if ro {
        file_backend::FileBackend::open_read_only(Path::new(path))
            .map(|b| Box::new(b) as Box<dyn wasm_vm_core::block::BlockBackend>)
    } else {
        file_backend::FileBackend::open(Path::new(path))
            .map(|b| Box::new(b) as Box<dyn wasm_vm_core::block::BlockBackend>)
    };
    opened.map_err(|e| {
        eprintln!("wasm-vm: cannot open drive {path}: {e}");
        ExitCode::from(2)
    })
}

type AssembledMachine = (
    Box<Machine>,
    Rc<std::cell::RefCell<wasm_vm_core::dev::uart16550::Uart16550>>,
    Option<Rc<std::cell::RefCell<wasm_vm_core::dev::virtio::console::ConsoleState>>>,
    Option<Rc<std::cell::RefCell<wasm_vm_core::dev::virtio::gpu::GpuState>>>,
    DisplayMetricHandle,
);

#[cfg(feature = "gpu-trace")]
type DisplayMetricHandle = Option<Rc<std::cell::RefCell<DisplayMetrics>>>;

#[cfg(not(feature = "gpu-trace"))]
type DisplayMetricHandle = Option<()>;

fn assemble(
    a: &BootArgs,
    kernel: &[u8],
    initrd: &Option<Vec<u8>>,
    console: &SharedStdout,
) -> Result<AssembledMachine, ExitCode> {
    let ram_bytes = a.ram_mib.saturating_mul(1024 * 1024);
    // E4-T40c3: with page units, the machine (and every buffer a unit touches) is allocated in the
    // arena the units' wasm memory is based at.
    let mut m = jit_runtime::page_units::in_arena(|| Box::new(Machine::new(ram_bytes)));
    m.set_storm_detect(!a.no_storm_detect); // E2-T20
    m.set_block_cache(a.block_cache); // E4-T05: default off; additive decode-cache toggle
    m.set_interrupt_batching(a.interrupt_batching); // E4-T05 Phase C: block-boundary interrupt poll
    m.set_turbo(!a.no_turbo);
    if let Some(entries) = a.decoded_cache_entries {
        jit_runtime::page_units::in_arena(|| m.set_block_cache_capacity(entries));
    }
    // E4-T29 (NATIVE): opt-in JIT. Construct the wasmtime executor exactly as the jit-runtime tests
    // do, then enable the JIT. `set_jit(true)` also turns the block cache on (discovery is the JIT's
    // front end); the block-boundary interrupt poll matches the proven test config. Off by default:
    // when `--jit` is absent the executor stays `None` and `try_jit_block` is a no-op, so the boot is
    // byte-identical to the interpreter oracle.
    if a.jit {
        m.set_executor(Box::new(jit_runtime::WasmtimeExecutor::new()));
        if let Some(k) = a.jit_batch_size {
            m.set_batch_size(k); // E4-T19 A/B: k=1 is the unbatched control
        }
        if let Some(t) = a.jit_threshold {
            m.set_hotness_threshold(t);
        }
        m.set_jit(true);
        m.set_interrupt_batching(true);
        if a.no_chain {
            m.set_chaining(false); // E4-T18 A/B: chain-following off, dispatch per block
        }
    }
    if a.profile {
        m.set_host_timer(Rc::new(MonotonicTimer::new())); // E4-T01: arms profiling + injects the timer
    }

    // --- devices, in dependency order (PLIC before its consumers) ---
    m.enable_clint(a.icount_divider);
    m.enable_plic();
    match a.fixed_rtc_ns {
        Some(ns) => m.enable_rtc(Box::new(FixedClock(ns))),
        None => m.enable_rtc(Box::new(SystemClock)),
    };
    m.enable_syscon(); // E2-T17: poweroff/reboot finisher at TEST_BASE
    let uart = m.enable_uart16550();
    // virtio: a real blk device if --drive was given, else the 8 empty mmio slots the DTB
    // advertises (the kernel probes each address; an unbacked window would fault). Slots 1–3 are
    // reserved for net, rng, and the E5-T11 keyboard, so additional disks begin at slot 4. Linux
    // still enumerates the block devices in probe order as /dev/vda, /dev/vdb, … despite the
    // unused virtio-mmio windows between them.
    if a.drive.is_empty() {
        let _ = m.enable_virtio_slots(None);
    } else {
        // First drive claims slot 0 (/dev/vda). E4-T03's extra drive and any later drives use the
        // first slots after the keyboard reservation.
        let first = open_drive_backend(&a.drive[0])?;
        let _ = m.enable_virtio_blk(first);
        for (slot, spec) in (4..).zip(a.drive.iter().skip(1)) {
            let backend = open_drive_backend(spec)?;
            let _ = m.enable_virtio_blk_at(slot, backend);
        }
        if a.blk_log {
            m.enable_blk_log(); // E2-T19: trace requests to stderr
        }
    }
    if a.net_slirp {
        // E3-T14: slirp-backed virtio-net in slot 1 — the guest's frames terminate in the
        // user-mode TCP/IP stack and guest-initiated TCP is NATed onto real outbound sockets.
        let config = crate::net_backend::SlirpConfig {
            lease_secs: a.net_slirp_lease_secs.max(1),
            mtu: a.net_slirp_mtu.clamp(576, 1500),
        };
        let file_transfer = crate::file_transfer_fixture::FileTransferFixture {
            uploads: a.wvft_upload.clone(),
            download_dir: a.wvft_download_dir.clone(),
        };
        let _ = m.enable_virtio_net(Box::new(
            crate::net_backend::SlirpBackend::with_config_and_file_transfer(
                crate::net_backend::GATEWAY_MAC,
                config,
                file_transfer,
            ),
        ));
    } else if a.net {
        // E3-T13: loopback-backed virtio-net in slot 1 (the DTB already advertises all 8
        // slots, so the stock virtio_net driver probes it with no DTB change).
        let _ = m.enable_virtio_net(Box::new(
            wasm_vm_core::dev::virtio::net::LoopbackBackend::new(),
        ));
    }
    if a.virtio_rng {
        // virtio-rng in slot 2, backed by the OS CSPRNG — seeds the guest CRNG promptly.
        let _ = match a.virtio_rng_seed {
            Some(seed) => m.enable_virtio_rng(Box::new(crate::os_entropy::SeededEntropy(seed))),
            None => m.enable_virtio_rng(Box::new(crate::os_entropy::OsEntropy)),
        };
    }
    // E5-T11c: the concrete keyboard is present on every native Linux boot, so the rebuilt guest
    // can bind /dev/input/event0 before the host's first key injection.
    let _ = m.enable_virtio_keyboard();
    if a.browser_topology {
        // Match crates/wasm::assemble exactly: pointer slots 4/5, sound slot 6, GPU slot 7, and
        // the browser-only agent console in the ninth platform window (slot 8).
        let _ = m.enable_virtio_pointer();
    }
    #[cfg(feature = "gpu-trace")]
    if !a.browser_topology && a.display_workload {
        // T16b drives the real evdev path, so reserve the same absolute tablet and relative mouse
        // slots as the browser assembly before sound/GPU claim the remaining virtio windows.
        let _ = m.enable_virtio_pointer();
    }
    // E5-T19d: reserve a free post-input virtio slot for the guest's four-queue sound device. The
    // native default is headless, but it is still paced by a monotonic clock so `aplay` exercises
    // the same non-bursting completion path as the later capture sink.
    let _ = m.enable_virtio_snd_with_audio_and_capture(
        Rc::new(MonotonicTimer::new()),
        Box::new(wasm_vm_core::dev::virtio::snd::NullSink::new()),
        a.enable_mic,
    );
    let agent_state = if a.browser_topology {
        let _ = m.enable_virtio_gpu(Box::new(wasm_vm_core::dev::virtio::gpu::NullSink));
        let state = m
            .enable_virtio_console_at(wasm_vm_core::platform::virt::VIRTIO_COUNT as usize - 1)
            .1;
        a.agent_proof.as_ref().map(|_| state)
    } else {
        a.agent_proof.as_ref().map(|_| m.enable_virtio_console().1)
    };

    #[cfg(feature = "gpu-trace")]
    let display_metrics = a
        .display_workload
        .then(|| Rc::new(std::cell::RefCell::new(DisplayMetrics::default())));
    #[cfg(not(feature = "gpu-trace"))]
    let display_metrics: DisplayMetricHandle = None;

    #[cfg(feature = "gpu-trace")]
    let gpu_state = if let Some(path) = &a.gpu_trace {
        let sink: Box<dyn wasm_vm_core::dev::virtio::gpu::FrameSink> =
            if let Some(metrics) = &display_metrics {
                Box::new(DisplaySink {
                    metrics: Rc::clone(metrics),
                })
            } else {
                Box::new(wasm_vm_core::dev::virtio::gpu::NullSink)
            };
        let Some((_, state)) = m.enable_virtio_gpu(sink) else {
            eprintln!(
                "wasm-vm: cannot attach virtio-gpu for trace {}; slots 4..7 are occupied",
                path.display()
            );
            return Err(ExitCode::from(2));
        };
        state.borrow_mut().enable_command_trace();
        Some(state)
    } else {
        None
    };
    #[cfg(not(feature = "gpu-trace"))]
    let gpu_state = None;

    // Built-in SBI firmware + its console channel (earlycon=sbi / legacy putchar).
    m.enable_builtin_sbi();
    m.sbi_set_console(Box::new(console.clone()));

    // --- lay out the boot triple: Image @ KERNEL_BASE, then initrd, then DTB near top ---
    // Lay out kernel + initrd + DTB and enter S-mode via the SHARED core assembler (same code
    // the wasm boundary uses — the placement lives in exactly one place).
    let initrd_slice = initrd.as_deref();
    let layout = match m.place_and_boot(kernel, initrd_slice, &a.append) {
        Ok(l) => l,
        Err(e) => {
            let msg = match e {
                wasm_vm_core::BootError::KernelTooBig => format!(
                    "kernel ({} bytes) runtime footprint does not fit in {} MiB RAM",
                    kernel.len(),
                    a.ram_mib
                ),
                wasm_vm_core::BootError::InitrdNoFit => format!(
                    "initrd ({} bytes) does not fit between the kernel and the DTB — grow --ram-mib",
                    initrd_slice.map_or(0, |b| b.len())
                ),
                wasm_vm_core::BootError::DtbNoFit => "DTB does not fit in RAM".to_string(),
                wasm_vm_core::BootError::KernelEndOverflow => {
                    "kernel_end too large to align an initrd above".to_string()
                }
                wasm_vm_core::BootError::PlatformInvalid => {
                    format!("invalid platform for {} MiB RAM", a.ram_mib)
                }
                wasm_vm_core::BootError::Load(f) => format!("blob placement failed: {f:?}"),
            };
            eprintln!("wasm-vm: {msg}");
            return Err(ExitCode::from(2));
        }
    };

    eprintln!(
        "wasm-vm: booting kernel={} bytes @ {:#x} (footprint_end={:#x}), initrd={} bytes @ {}, dtb={} bytes @ {:#x}, {} MiB RAM",
        kernel.len(),
        platform::virt::KERNEL_BASE,
        layout.kernel_end,
        initrd.as_ref().map_or(0, |b| b.len()),
        layout.initrd.map_or("none".to_string(), |p| format!(
            "{:#x}..{:#x}",
            p.start, p.end
        )),
        layout.dtb_len,
        layout.dtb_addr,
        a.ram_mib,
    );
    Ok((m, uart, agent_state, gpu_state, display_metrics))
}

#[cfg(feature = "gpu-trace")]
fn gpu_command_name(command: u32) -> &'static str {
    use wasm_vm_core::dev::virtio::gpu::protocol as p;
    match command {
        p::CMD_GET_DISPLAY_INFO => "GET_DISPLAY_INFO",
        p::CMD_GET_EDID => "GET_EDID",
        p::CMD_GET_CAPSET_INFO => "GET_CAPSET_INFO",
        p::CMD_GET_CAPSET => "GET_CAPSET",
        p::CMD_RESOURCE_CREATE_2D => "RESOURCE_CREATE_2D",
        p::CMD_RESOURCE_ATTACH_BACKING => "RESOURCE_ATTACH_BACKING",
        p::CMD_RESOURCE_DETACH_BACKING => "RESOURCE_DETACH_BACKING",
        p::CMD_RESOURCE_UNREF => "RESOURCE_UNREF",
        p::CMD_SET_SCANOUT => "SET_SCANOUT",
        p::CMD_TRANSFER_TO_HOST_2D => "TRANSFER_TO_HOST_2D",
        p::CMD_RESOURCE_FLUSH => "RESOURCE_FLUSH",
        0 => "INVALID_HEADER",
        _ => "UNKNOWN",
    }
}

#[cfg(feature = "gpu-trace")]
fn gpu_response_name(response: u32) -> &'static str {
    use wasm_vm_core::dev::virtio::gpu::protocol as p;
    match response {
        p::RESP_OK_NODATA => "RESP_OK_NODATA",
        p::RESP_OK_DISPLAY_INFO => "RESP_OK_DISPLAY_INFO",
        p::RESP_OK_CAPSET_INFO => "RESP_OK_CAPSET_INFO",
        p::RESP_OK_CAPSET => "RESP_OK_CAPSET",
        p::RESP_OK_EDID => "RESP_OK_EDID",
        p::RESP_ERR_UNSPEC => "RESP_ERR_UNSPEC",
        p::RESP_ERR_OUT_OF_MEMORY => "RESP_ERR_OUT_OF_MEMORY",
        p::RESP_ERR_INVALID_RESOURCE_ID => "RESP_ERR_INVALID_RESOURCE_ID",
        p::RESP_ERR_INVALID_SCANOUT_ID => "RESP_ERR_INVALID_SCANOUT_ID",
        p::RESP_ERR_INVALID_PARAMETER => "RESP_ERR_INVALID_PARAMETER",
        0 => "NO_RESPONSE",
        _ => "UNKNOWN_RESPONSE",
    }
}

#[cfg(feature = "gpu-trace")]
fn write_gpu_trace(
    path: &Path,
    state: &Rc<std::cell::RefCell<wasm_vm_core::dev::virtio::gpu::GpuState>>,
) -> io::Result<()> {
    let (records, dropped) = {
        let state = state.borrow();
        (state.command_trace(), state.command_trace_dropped())
    };
    let mut output = String::new();
    writeln!(output, "wasm-vm virtio-gpu command trace v1").unwrap();
    writeln!(output, "records={} dropped={dropped}", records.len()).unwrap();
    for record in records {
        let dimensions = match (record.resource_width, record.resource_height) {
            (Some(width), Some(height)) => format!("{width}x{height}"),
            _ => "-".to_string(),
        };
        let scanout = record
            .scanout
            .map_or_else(|| "-".to_string(), |value| value.to_string());
        let resource = record
            .resource_id
            .map_or_else(|| "-".to_string(), |value| value.to_string());
        writeln!(
            output,
            "seq={} command={}({:#010x}) response={}({:#010x}) scanout={} resource={} dimensions={} avail={} used={} head={} len={}",
            record.sequence,
            gpu_command_name(record.command_type),
            record.command_type,
            gpu_response_name(record.response_type),
            record.response_type,
            scanout,
            resource,
            dimensions,
            record.avail_idx,
            record.used_idx,
            record.used_head,
            record.response_len,
        )
        .unwrap();
    }
    std::fs::write(path, output)
}

/// Run one assembled machine to its terminal [`RunOutcome`], executing in quanta while pumping
/// UART output → stdout and host stdin → the UART RX FIFO (rate-limited to its free space so a
/// pasted line can't overrun). `pending` carries un-fed host input across quanta (and reboots).
/// E2-T25 boot profiler. Detects guest phase markers in the console byte stream and, at each
/// marker's FIRST sighting, stamps host wall time (allowed here — this is the CLI, not core, so
/// the determinism gate does not apply) and the retired-instruction count. `report()` then prints
/// a phase table (per-phase wall ms, retired, derived MIPS) and per-device MMIO access counts.
/// The host-time split (CPU vs device handlers vs I/O) comes from an external flamegraph — see
/// docs/perf-baseline.md; the deterministic device counts here cross-check it.
struct BootProfiler {
    start: std::time::Instant,
    tail: String,
    /// (phase label, needle substring); a phase fires on the FIRST line containing its needle.
    markers: Vec<(&'static str, &'static str)>,
    /// (label, wall_ms, retired) at first sighting, in the order phases fired.
    hits: Vec<(&'static str, u128, u64)>,
    seen: Vec<bool>,
    /// Set once a TERMINAL marker (userland reached) fires; the run loop stops profiling boots
    /// here so the total reflects boot-to-userland, not the idle spin that follows under --no-input.
    done: bool,
}

impl BootProfiler {
    fn new() -> Self {
        // Markers present across busybox-initramfs and Alpine boots; unseen ones are simply omitted.
        let markers = vec![
            ("kernel-entry", "Linux version"),
            ("console-up", "printk: console"),
            ("rootfs-mounted", "VFS: Mounted root"),
            ("init-handoff", "Freeing unused kernel"),
            ("busybox-userland", "userland up"),
            ("getty-login", "login:"),
        ];
        let n = markers.len();
        Self {
            start: std::time::Instant::now(),
            tail: String::new(),
            markers,
            hits: Vec::new(),
            seen: vec![false; n],
            done: false,
        }
    }

    /// Feed one quantum's console output + the current retired count; record any first-seen markers.
    fn feed(&mut self, out: &[u8], retired: u64) {
        if out.is_empty() {
            return;
        }
        self.tail.push_str(&String::from_utf8_lossy(out));
        for (i, (label, needle)) in self.markers.iter().enumerate() {
            if !self.seen[i] && self.tail.contains(needle) {
                self.seen[i] = true;
                self.hits
                    .push((label, self.start.elapsed().as_millis(), retired));
                // "userland up" (busybox) or "login:" (getty) means the boot is complete.
                if *label == "busybox-userland" || *label == "getty-login" {
                    self.done = true;
                }
            }
        }
        // Keep only a short tail so a marker split across quanta still matches, without unbounded
        // growth. Snap the cut to a char boundary: `from_utf8_lossy` yields valid UTF-8, but a
        // multibyte char (e.g. a U+FFFD from a non-ASCII dmesg byte) straddling `len-256` would make
        // `split_off` PANIC — a profiling flag must never be able to crash the emulator.
        if self.tail.len() > 512 {
            let mut cut = self.tail.len() - 256;
            while cut < self.tail.len() && !self.tail.is_char_boundary(cut) {
                cut += 1;
            }
            self.tail = self.tail.split_off(cut);
        }
    }

    /// Map a device window base to a human name via the platform memory map.
    fn device_name(base: u64) -> &'static str {
        use wasm_vm_core::platform::virt::{
            CLINT_BASE, PLIC_BASE, RTC_BASE, UART0_BASE, VIRTIO_BASE,
        };
        match base {
            b if b == UART0_BASE => "uart16550",
            b if b == CLINT_BASE => "clint",
            b if b == PLIC_BASE => "plic",
            b if b == RTC_BASE => "goldfish-rtc",
            b if (VIRTIO_BASE..VIRTIO_BASE + 8 * 0x1000).contains(&b) => "virtio-mmio",
            _ => "other",
        }
    }

    /// Pretty phase table + per-device counts + a JSON blob, to stderr.
    fn report(&self, device_hits: &[(u64, u64)], total_retired: u64) {
        let total_ms = self.start.elapsed().as_millis();
        eprintln!("\n=== E2-T25 boot profile ===");
        eprintln!("phase              wall_ms   d_wall_ms   d_retired      phase_MIPS");
        let (mut pw, mut pr) = (0u128, 0u64);
        let mut json_phases = String::new();
        for (label, wall_ms, retired) in &self.hits {
            let dw = wall_ms.saturating_sub(pw);
            let dr = retired.saturating_sub(pr);
            let mips = if dw > 0 {
                dr as f64 / dw as f64 / 1000.0
            } else {
                0.0
            };
            eprintln!("{label:<18}{wall_ms:>8}{dw:>12}{dr:>12}{mips:>16.2}");
            if !json_phases.is_empty() {
                json_phases.push(',');
            }
            json_phases.push_str(&format!(
                "{{\"phase\":\"{label}\",\"wall_ms\":{wall_ms},\"retired\":{retired},\"phase_mips\":{mips:.2}}}"
            ));
            pw = *wall_ms;
            pr = *retired;
        }
        let overall_mips = if total_ms > 0 {
            total_retired as f64 / total_ms as f64 / 1000.0
        } else {
            0.0
        };
        eprintln!("total: {total_ms} ms, {total_retired} retired, overall {overall_mips:.2} MIPS");
        eprintln!("\nper-device MMIO accesses:");
        let mut json_dev = String::new();
        for (base, hits) in device_hits {
            let name = Self::device_name(*base);
            eprintln!("  {name:<14} {hits:>12}  (@ {base:#x})");
            if !json_dev.is_empty() {
                json_dev.push(',');
            }
            json_dev.push_str(&format!(
                "{{\"device\":\"{name}\",\"base\":\"{base:#x}\",\"accesses\":{hits}}}"
            ));
        }
        eprintln!(
            "\nPROFILE_JSON {{\"total_ms\":{total_ms},\"total_retired\":{total_retired},\"overall_mips\":{overall_mips:.2},\"phases\":[{json_phases}],\"devices\":[{json_dev}]}}"
        );
    }
}

/// E5-T11c: deterministic host hook for the serial evdev proof. The guest-side command prints
/// the marker only after it has opened `/dev/input/event0`; the next machine boundary then carries
/// one make frame and one break frame through the real virtio-input eventq.
struct KeyboardProof {
    tail: String,
    injected: bool,
    last_pending_events: Option<usize>,
    burst_pairs: Option<u16>,
}

impl KeyboardProof {
    const MARKER: &'static str = "WVM_KB_INJECT";

    fn new(burst_pairs: Option<u16>) -> Self {
        Self {
            tail: String::new(),
            injected: false,
            last_pending_events: None,
            burst_pairs,
        }
    }

    fn feed(&mut self, out: &[u8], machine: &mut Machine) {
        if self.injected || out.is_empty() {
            return;
        }
        self.tail.push_str(&String::from_utf8_lossy(out));
        if self.tail.contains(Self::MARKER) {
            let Some(state) = machine.keyboard_input() else {
                eprintln!("wasm-vm: keyboard proof marker observed without a keyboard device");
                self.injected = true;
                return;
            };
            let mut state = state.borrow_mut();
            use wasm_vm_core::dev::virtio::input::EV_KEY;
            use wasm_vm_core::dev::virtio::input::keyboard::KEY_A;
            const KEY_B: u16 = 48; // Linux input-event-codes.h; completion sentinel only.
            if let Some(pairs) = self.burst_pairs {
                // A proof fixture must not drop events in the host before testing the
                // Linux client's bounded queue. This does not change normal input policy.
                state.set_pending_event_budget(usize::from(pairs) * 4 + 2);
            }
            for _ in 0..self.burst_pairs.unwrap_or(1) {
                state.inject_event(EV_KEY, KEY_A, 1);
                state.sync();
                state.inject_event(EV_KEY, KEY_A, 0);
                state.sync();
            }
            if let Some(pairs) = self.burst_pairs {
                state.inject_event(EV_KEY, KEY_B, 1);
                state.sync();
                eprintln!(
                    "wasm-vm: keyboard burst proof pairs={pairs} events={}",
                    usize::from(pairs) * 4 + 2
                );
            }
            self.injected = true;
            eprintln!("wasm-vm: keyboard proof injected KEY_A make/break frames");
        }
        if self.tail.len() > 512 {
            let mut cut = self.tail.len() - 256;
            while cut < self.tail.len() && !self.tail.is_char_boundary(cut) {
                cut += 1;
            }
            self.tail = self.tail.split_off(cut);
        }
    }

    fn observe(&mut self, machine: &Machine) {
        if !self.injected {
            return;
        }
        let Some(state) = machine.keyboard_input() else {
            return;
        };
        let pending = state.borrow().pending_events();
        if self.last_pending_events != Some(pending) {
            eprintln!("wasm-vm: keyboard proof pending events={pending}");
            self.last_pending_events = Some(pending);
        }
    }
}

/// E5-T16b/c: the native side of the shared display workload. The driver owns the serial script
/// and supplies the exact typing text through an environment variable; this object owns only
/// guest input injection and phase accounting.  Every counter is sampled at a guest-emitted
/// metric line plus the core's retired-instruction/GPU counters, so no host-native finalist value
/// is substituted for a guest observation.
#[cfg(feature = "gpu-trace")]
struct DisplayWorkload {
    started: std::time::Instant,
    tail: String,
    line_buffer: String,
    next_phase: usize,
    phases: Vec<serde_json::Value>,
    marker_sequence: Vec<String>,
    metric: Option<DisplayGuestMetric>,
    previous_end: Option<DisplayPoint>,
    error: Option<String>,
    foot_started: bool,
    compositor_started: bool,
    terminal_exited: bool,
    compositor_exited: bool,
    compositor: String,
    compositor_marker: String,
    marker_prefix: String,
    typing_text: String,
    typing_text_sha256: String,
    typing_frames: u64,
    typing_rejected_events: u64,
    drag_frames: u64,
    drag_rejected_events: u64,
    metrics: Rc<std::cell::RefCell<DisplayMetrics>>,
    gpu_state: Option<Rc<std::cell::RefCell<wasm_vm_core::dev::virtio::gpu::GpuState>>>,
}

#[cfg(feature = "gpu-trace")]
#[derive(Clone)]
struct DisplayGuestMetric {
    phase: String,
    rss_bytes: u64,
    interrupts: u64,
}

#[cfg(feature = "gpu-trace")]
#[derive(Clone, Copy)]
struct DisplayPoint {
    wall_ms: f64,
    guest_instructions: u64,
    uploaded_bytes: u64,
    idle_wakeups: u64,
}

#[cfg(feature = "gpu-trace")]
impl DisplayWorkload {
    const MARKERS: [&'static str; 6] = [
        "E5T16A_COLD_START_DONE",
        "E5T16A_IDLE_DONE",
        "E5T16A_OPEN_TERMINAL_DONE",
        "E5T16A_TYPE_100_DONE",
        "E5T16A_DRAG_300_DONE",
        "E5T16A_CLOSE_DONE",
    ];
    const PHASES: [&'static str; 6] = [
        "COLD_START",
        "IDLE",
        "OPEN_TERMINAL",
        "TYPE_100",
        "DRAG_300",
        "CLOSE",
    ];

    fn new(
        metrics: Rc<std::cell::RefCell<DisplayMetrics>>,
        gpu_state: Option<Rc<std::cell::RefCell<wasm_vm_core::dev::virtio::gpu::GpuState>>>,
        machine: &Machine,
    ) -> Result<Self, String> {
        let compositor =
            std::env::var("E5_T16_DISPLAY_COMPOSITOR").unwrap_or_else(|_| "labwc".to_string());
        let (marker_prefix, typing_text_var, typing_sha_var) = Self::profile(&compositor)?;
        let typing_text = std::env::var(typing_text_var)
            .map_err(|_| format!("{typing_text_var} is not set by the workload driver"))?;
        if typing_text.chars().count() != 100 {
            return Err(format!(
                "{typing_text_var} must contain 100 characters, got {}",
                typing_text.chars().count()
            ));
        }
        let expected_sha = std::env::var(typing_sha_var)
            .map_err(|_| format!("{typing_sha_var} is not set by the workload driver"))?;
        let actual_sha = format!("{:x}", Sha256::digest(typing_text.as_bytes()));
        if actual_sha != expected_sha {
            return Err(format!(
                "typing text digest mismatch: expected {expected_sha}, computed {actual_sha}"
            ));
        }
        let keyboard = machine
            .keyboard_input()
            .ok_or_else(|| "display workload requires the virtio keyboard".to_string())?;
        let tablet = machine
            .tablet_input()
            .ok_or_else(|| "display workload requires the virtio tablet".to_string())?;
        // A shifted key is a four-event stream (shift down/key down, then key up/shift up, each
        // terminated by SYN_REPORT). The interactive keyboard budget leaves a fixed margin over
        // the 100-character plan while retaining InputState's bounded whole-frame policy.
        keyboard.borrow_mut().set_pending_event_budget(
            wasm_vm_core::dev::virtio::input::keyboard::INTERACTIVE_PENDING_EVENT_BUDGET,
        );
        tablet.borrow_mut().set_pending_event_budget(512);
        Ok(Self {
            started: std::time::Instant::now(),
            tail: String::new(),
            line_buffer: String::new(),
            next_phase: 0,
            phases: Vec::new(),
            marker_sequence: Vec::new(),
            metric: None,
            previous_end: None,
            error: None,
            foot_started: false,
            compositor_started: false,
            terminal_exited: false,
            compositor_exited: false,
            compositor_marker: compositor.to_ascii_uppercase(),
            compositor,
            marker_prefix: marker_prefix.to_string(),
            typing_text,
            typing_text_sha256: actual_sha,
            typing_frames: 0,
            typing_rejected_events: 0,
            drag_frames: 0,
            drag_rejected_events: 0,
            metrics,
            gpu_state,
        })
    }

    fn profile(compositor: &str) -> Result<(&'static str, &'static str, &'static str), String> {
        match compositor {
            "labwc" => Ok((
                "E5T16B",
                "E5_T16B_TYPING_TEXT",
                "E5_T16B_TYPING_TEXT_SHA256",
            )),
            "weston" => Ok((
                "E5T16C",
                "E5_T16C_TYPING_TEXT",
                "E5_T16C_TYPING_TEXT_SHA256",
            )),
            other => Err(format!(
                "E5_T16_DISPLAY_COMPOSITOR must be labwc or weston, got {other:?}"
            )),
        }
    }

    fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn is_complete(&self) -> bool {
        self.next_phase == Self::MARKERS.len()
    }

    fn fail(&mut self, message: impl Into<String>) {
        if self.error.is_none() {
            self.error = Some(message.into());
        }
    }

    fn feed(&mut self, out: &[u8], machine: &mut Machine) {
        if self.error.is_some() || out.is_empty() {
            return;
        }
        let text = String::from_utf8_lossy(out);
        self.line_buffer.push_str(&text);
        while let Some(newline) = self.line_buffer.find('\n') {
            let line = self.line_buffer[..newline]
                .trim_end_matches('\r')
                .to_string();
            self.line_buffer.drain(..=newline);
            self.observe_line(&line);
        }
        self.tail.push_str(&text);
        if self.tail.len() > 8_192 {
            let mut cut = self.tail.len() - 4_096;
            while cut < self.tail.len() && !self.tail.is_char_boundary(cut) {
                cut += 1;
            }
            self.tail = self.tail.split_off(cut);
        }
        loop {
            if self.next_phase >= Self::MARKERS.len() {
                break;
            }
            let expected = Self::MARKERS[self.next_phase];
            if let Some(position) = self.tail.find(expected) {
                let end = position + expected.len();
                self.tail.drain(..end);
                self.record_marker(machine, expected);
                if self.error.is_some() {
                    return;
                }
                continue;
            }
            if Self::MARKERS[self.next_phase + 1..]
                .iter()
                .any(|marker| self.tail.contains(marker))
            {
                self.fail(format!("phase marker out of order; expected {}", expected));
            }
            break;
        }
    }

    fn observe_line(&mut self, line: &str) {
        let foot_started = format!("{}_FOOT_STARTED=1", self.marker_prefix);
        if line.contains(&foot_started) {
            self.foot_started = true;
        }
        let compositor_started = format!(
            "{}_{}_STARTED=1",
            self.marker_prefix, self.compositor_marker
        );
        if line.contains(&compositor_started) {
            self.compositor_started = true;
        }
        let app_exited = format!("{}_APP_EXITED=1", self.marker_prefix);
        if line.contains(&app_exited) {
            self.terminal_exited = true;
        }
        let compositor_exited = format!("{}_WM_EXITED=1", self.marker_prefix);
        if line.contains(&compositor_exited) {
            self.compositor_exited = true;
        }
        let metric_marker = format!("{}_METRIC phase=", self.marker_prefix);
        let Some(metric_start) = line.find(&metric_marker) else {
            return;
        };
        let fields = line[metric_start..].split_whitespace();
        let mut phase = None;
        let mut rss_bytes = None;
        let mut interrupts = None;
        for field in fields {
            if let Some(value) = field.strip_prefix("phase=") {
                phase = Some(value.to_string());
            } else if let Some(value) = field.strip_prefix("rss=") {
                rss_bytes = value.parse::<u64>().ok();
            } else if let Some(value) = field.strip_prefix("interrupts=") {
                interrupts = value.parse::<u64>().ok();
            }
        }
        match (phase, rss_bytes, interrupts) {
            (Some(phase), Some(rss_bytes), Some(interrupts)) if rss_bytes > 0 => {
                self.metric = Some(DisplayGuestMetric {
                    phase,
                    rss_bytes,
                    interrupts,
                });
            }
            (Some(_), Some(_), Some(_)) => self.fail("guest metric reported non-positive RSS"),
            _ => {
                // The command echo contains the printf format string, not numeric observations;
                // ignore it.  A real phase marker without a later numeric line is rejected below.
            }
        }
    }

    fn point(&self, metric: &DisplayGuestMetric) -> DisplayPoint {
        let metrics = self.metrics.borrow();
        DisplayPoint {
            wall_ms: self.started.elapsed().as_secs_f64() * 1_000.0,
            guest_instructions: 0,
            uploaded_bytes: metrics.uploaded_bytes,
            idle_wakeups: metric.interrupts,
        }
    }

    fn record_marker(&mut self, machine: &mut Machine, marker: &str) {
        let index = self.next_phase;
        let phase_name = Self::PHASES[index];
        let Some(metric) = self.metric.clone() else {
            self.fail(format!("{phase_name} marker has no guest metric"));
            return;
        };
        if metric.phase != phase_name {
            self.fail(format!(
                "metric phase {} does not match marker {phase_name}",
                metric.phase
            ));
            return;
        }
        let mut end = self.point(&metric);
        end.guest_instructions = machine.irq_stats().retired;
        let start = self.previous_end.unwrap_or(DisplayPoint {
            wall_ms: 0.0,
            guest_instructions: 0,
            uploaded_bytes: 0,
            idle_wakeups: 0,
        });
        if end.wall_ms < start.wall_ms
            || end.guest_instructions < start.guest_instructions
            || end.uploaded_bytes < start.uploaded_bytes
            || end.idle_wakeups < start.idle_wakeups
        {
            self.fail(format!("non-monotonic counters at {phase_name}"));
            return;
        }
        let details = match phase_name {
            "COLD_START" => json!({}),
            "IDLE" => json!({
                "requestedMs": 1_000,
                "measuredMs": end.wall_ms - start.wall_ms,
            }),
            "OPEN_TERMINAL" => {
                if !self.compositor_started || !self.foot_started {
                    self.fail(format!(
                        "open-terminal marker arrived without {} and foot start proofs",
                        self.compositor
                    ));
                    return;
                }
                json!({
                    "compositor": self.compositor,
                    "terminal": "foot",
                    "renderer": "pixman",
                })
            }
            "TYPE_100" => {
                if self.typing_frames == 0 || self.typing_rejected_events != 0 {
                    self.fail("type-100 marker arrived without an accepted keyboard stream");
                    return;
                }
                json!({
                    "characters": 100,
                    "textSha256": self.typing_text_sha256,
                    "frames": self.typing_frames,
                    "rejectedEvents": self.typing_rejected_events,
                })
            }
            "DRAG_300" => {
                if self.drag_frames != 32 || self.drag_rejected_events != 0 {
                    self.fail("drag-300 marker arrived without the complete tablet stream");
                    return;
                }
                json!({
                    "axis": "x",
                    "deltaPx": 300,
                    "steps": 30,
                    "frames": self.drag_frames,
                    "rejectedEvents": self.drag_rejected_events,
                })
            }
            "CLOSE" => {
                if !self.terminal_exited || !self.compositor_exited {
                    self.fail("close marker arrived without terminal/compositor exit proofs");
                    return;
                }
                json!({
                    "applicationExited": true,
                    "compositorExited": true,
                })
            }
            _ => unreachable!(),
        };
        self.phases.push(json!({
            "id": phase_name.to_ascii_lowercase().replace('_', "-"),
            "marker": marker,
            "start": {
                "wallMs": start.wall_ms,
                "guestInstructions": start.guest_instructions,
                "uploadedBytes": start.uploaded_bytes,
                "idleWakeups": start.idle_wakeups,
            },
            "end": {
                "wallMs": end.wall_ms,
                "guestInstructions": end.guest_instructions,
                "uploadedBytes": end.uploaded_bytes,
                "idleWakeups": end.idle_wakeups,
            },
            "peakRssBytes": metric.rss_bytes,
            "outcome": "passed",
            "details": details,
        }));
        self.marker_sequence.push(marker.to_string());
        self.previous_end = Some(end);
        self.next_phase += 1;
        if phase_name == "OPEN_TERMINAL" {
            self.inject_typing(machine);
        } else if phase_name == "TYPE_100" {
            self.inject_drag(machine);
        }
    }

    fn key_for(character: char) -> Option<(u16, bool)> {
        const LETTER_CODES: [u16; 26] = [
            30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47,
            17, 45, 21, 44,
        ];
        const DIGIT_CODES: [u16; 10] = [2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
        if character.is_ascii_lowercase() {
            return Some((LETTER_CODES[(character as u8 - b'a') as usize], false));
        }
        if character.is_ascii_uppercase() {
            return Some((LETTER_CODES[(character as u8 - b'A') as usize], true));
        }
        if character.is_ascii_digit() {
            let index = if character == '0' {
                9
            } else {
                (character as u8 - b'1') as usize
            };
            return Some((DIGIT_CODES[index], false));
        }
        Some(match character {
            ' ' => (57, false),
            '.' => (52, false),
            ',' => (51, false),
            ':' => (39, true),
            ';' => (39, false),
            '!' => (2, true),
            '?' => (53, true),
            '-' => (12, false),
            '_' => (12, true),
            _ => return None,
        })
    }

    fn inject_typing(&mut self, machine: &mut Machine) {
        use wasm_vm_core::dev::virtio::input::EV_KEY;
        let Some(state) = machine.keyboard_input() else {
            self.fail("keyboard disappeared before typing phase");
            return;
        };
        for character in self.typing_text.chars() {
            let Some((code, shifted)) = Self::key_for(character) else {
                self.fail(format!(
                    "no PC-105 mapping for typing character {character:?}"
                ));
                return;
            };
            let mut input = state.borrow_mut();
            if shifted && !input.inject_event(EV_KEY, 42, 1) {
                self.typing_rejected_events += 1;
            }
            if !input.inject_event(EV_KEY, code, 1) {
                self.typing_rejected_events += 1;
            }
            input.sync();
            drop(input);
            let mut input = state.borrow_mut();
            if !input.inject_event(EV_KEY, code, 0) {
                self.typing_rejected_events += 1;
            }
            if shifted && !input.inject_event(EV_KEY, 42, 0) {
                self.typing_rejected_events += 1;
            }
            input.sync();
            self.typing_frames += 2;
        }
        eprintln!(
            "wasm-vm: {} injected {} keyboard frames ({} rejected events)",
            self.compositor, self.typing_frames, self.typing_rejected_events
        );
    }

    fn inject_drag(&mut self, machine: &mut Machine) {
        use wasm_vm_core::dev::virtio::input::{EV_ABS, EV_KEY, pointer};
        let Some(state) = machine.tablet_input() else {
            self.fail("tablet disappeared before drag phase");
            return;
        };
        let absolute = |pixels: u32, extent: u32| -> i32 {
            ((u64::from(pixels) * 32_767 + u64::from(extent / 2)) / u64::from(extent)) as i32
        };
        let x0 = absolute(100, 1_280);
        let y0 = absolute(100, 800);
        let x1 = absolute(400, 1_280);
        let y1 = y0;
        let mut frame = |events: &[(u16, u16, i32)]| {
            let mut input = state.borrow_mut();
            for (event_type, code, value) in events {
                let accepted = input.inject_event(*event_type, *code, *value);
                if !accepted {
                    self.drag_rejected_events += 1;
                }
            }
            input.sync();
            self.drag_frames += 1;
        };
        frame(&[
            (EV_ABS, pointer::ABS_X, x0),
            (EV_ABS, pointer::ABS_Y, y0),
            (EV_KEY, pointer::BTN_LEFT, 1),
        ]);
        for step in 1..=30u32 {
            let x = x0 + (((x1 - x0) as i64 * i64::from(step)) / 30) as i32;
            frame(&[(EV_ABS, pointer::ABS_X, x), (EV_ABS, pointer::ABS_Y, y1)]);
        }
        frame(&[
            (EV_ABS, pointer::ABS_X, x1),
            (EV_ABS, pointer::ABS_Y, y1),
            (EV_KEY, pointer::BTN_LEFT, 0),
        ]);
        eprintln!(
            "wasm-vm: {} injected {} tablet frames ({} rejected events)",
            self.compositor, self.drag_frames, self.drag_rejected_events
        );
    }

    fn capture(&self) -> serde_json::Value {
        let cursorq_events = self
            .gpu_state
            .as_ref()
            .map(|state| state.borrow().cursorq_commands())
            .unwrap_or(0);
        let cursorq_status = if cursorq_events > 0 {
            "observed".to_string()
        } else {
            format!(
                "capability-gap: {} submitted no cursorq chain during this run",
                self.compositor
            )
        };
        json!({
            "phases": self.phases,
            "observations": {
                "cursorqEvents": cursorq_events,
                "cursorqStatus": cursorq_status,
                "markerSequence": self.marker_sequence,
                "errors": [],
            },
        })
    }
}

#[cfg(not(feature = "gpu-trace"))]
struct DisplayWorkload;

#[cfg(not(feature = "gpu-trace"))]
impl DisplayWorkload {
    fn feed(&mut self, _out: &[u8], _machine: &mut Machine) {}

    fn error(&self) -> Option<&str> {
        None
    }
}

// These references are the long-lived boot-loop state; bundling them into a one-use context solely
// to satisfy the argument-count style lint would obscure their ownership and widen unrelated churn.
#[allow(clippy::too_many_arguments)]
fn run_machine<T: TraceSink>(
    a: &BootArgs,
    m: &mut Machine,
    uart: &Rc<std::cell::RefCell<wasm_vm_core::dev::uart16550::Uart16550>>,
    console: &SharedStdout,
    stdin_rx: Option<&mpsc::Receiver<Vec<u8>>>,
    pending: &mut std::collections::VecDeque<u8>,
    profiler: Option<&mut BootProfiler>,
    mut snap: Option<&mut SnapshotOnMarker>,
    mut keyboard_proof: Option<&mut KeyboardProof>,
    mut agent_proof: Option<&mut agent_proof::AgentProof>,
    mut display_workload: Option<&mut DisplayWorkload>,
    sink: &mut T,
) -> RunOutcome {
    let mut profiler = profiler;
    let mut total = 0u64;
    loop {
        if total >= a.max_instrs {
            return RunOutcome::MaxInstrs;
        }
        let step = a.quantum.min(a.max_instrs - total);
        let o = m.run_traced(step, sink);
        // Drain UART output → stdout every quantum so the boot log streams live.
        let out = uart.borrow_mut().take_output();
        console.write_bytes(&out);
        if let Some(proof) = keyboard_proof.as_deref_mut() {
            proof.feed(&out, m);
            proof.observe(m);
        }
        if let Some(proof) = agent_proof.as_deref_mut() {
            proof.pump(&out, uart);
        }
        if let Some(workload) = display_workload.as_deref_mut() {
            workload.feed(&out, m);
            if workload.error().is_some() {
                return RunOutcome::Exited(1);
            }
        }
        // E2-T25: feed the console stream + retired count to the profiler so it can stamp the
        // wall time + retired count at each guest phase marker's first sighting.
        if let Some(p) = profiler.as_deref_mut() {
            p.feed(&out, m.irq_stats().retired);
            // Boot reached userland → stop here so the profile total is boot time, not idle spin.
            if p.done {
                return RunOutcome::MaxInstrs;
            }
        }
        // E3-T12c4: scan for the snapshot trigger; on its first sighting take the resume snapshot
        // (quiesce + save_resume) and STOP — boot() resolves the fired/refused result.
        if let Some(s) = snap.as_deref_mut()
            && s.feed(&out, m)
        {
            return RunOutcome::MaxInstrs;
        }
        // E2-T19: drain the virtio-blk request trace → stderr (when --blk-log).
        if a.blk_log {
            for r in m.drain_blk_log() {
                let op = match r.rtype {
                    0 => "IN ",
                    1 => "OUT",
                    4 => "FLUSH",
                    8 => "GET_ID",
                    _ => "?",
                };
                eprintln!(
                    "blk: {op} sector={} len={} status={}",
                    r.sector, r.len, r.status
                );
            }
        }
        // Collect any newly-arrived host input, then feed the FIFO up to its free space.
        if let Some(rx) = stdin_rx {
            while let Ok(chunk) = rx.try_recv() {
                pending.extend(chunk);
            }
            if !pending.is_empty() {
                let mut u = uart.borrow_mut();
                let n = u.rx_free().min(pending.len());
                if n > 0 {
                    let batch: Vec<u8> = pending.drain(..n).collect();
                    u.push_input(&batch);
                }
            }
        }
        match o {
            RunOutcome::MaxInstrs => total += step,
            other => return other,
        }
    }
}

/// Spawn a thread that reads host stdin in chunks and forwards them over a channel. The
/// Machine and its `Rc<RefCell<Uart>>` stay single-threaded on the main thread; only raw
/// bytes (`Send`) cross the boundary.
fn spawn_stdin_reader() -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut stdin = io::stdin();
        let mut buf = [0u8; 256];
        loop {
            match stdin.read(&mut buf) {
                Ok(0) | Err(_) => break, // EOF or error: reader retires, boot keeps running
                Ok(n) => {
                    if tx.send(buf[..n].to_vec()).is_err() {
                        break; // main loop gone
                    }
                }
            }
        }
    });
    rx
}

#[cfg(test)]
mod critic_profiler_tests {
    use super::BootProfiler;

    /// SWEEP (E2-T25): regression for critic C2 — a multibyte char (U+FFFD from a non-ASCII
    /// dmesg byte) straddling the tail cut must not panic split_off. No test existed for the fix.
    #[test]
    fn non_ascii_console_bytes_never_panic_the_tail_cut() {
        let mut p = BootProfiler::new();
        // Feed lots of raw 0xFF bytes (each becomes a 3-byte U+FFFD) in awkward chunk sizes so
        // the len-256 cut lands mid-char repeatedly.
        for chunk in [1usize, 3, 7, 127, 255, 511, 513] {
            let bytes = vec![0xFFu8; chunk];
            for _ in 0..20 {
                p.feed(&bytes, 0);
            }
        }
        assert!(p.hits.is_empty(), "no phase markers in noise");
    }

    /// SWEEP (E2-T25): a phase marker split across two quanta must still be detected once,
    /// and a repeated marker must not double-fire.
    #[test]
    fn marker_split_across_quanta_fires_exactly_once() {
        let mut p = BootProfiler::new();
        p.feed(b"Linux ver", 10);
        assert!(p.hits.is_empty(), "half a needle is not a sighting");
        p.feed(b"sion 6.6.63\n", 20);
        assert_eq!(p.hits.len(), 1);
        assert_eq!(p.hits[0].0, "kernel-entry");
        assert_eq!(
            p.hits[0].2, 20,
            "stamped with the retired count at sighting"
        );
        p.feed(b"Linux version 6.6.63 again\n", 30);
        assert_eq!(p.hits.len(), 1, "first sighting only");
    }

    /// SWEEP (E2-T25): the terminal markers stop the profile.
    #[test]
    fn terminal_marker_sets_done() {
        let mut p = BootProfiler::new();
        assert!(!p.done);
        p.feed(b"wasm-vm login: ", 99);
        assert!(p.done, "getty-login is terminal");
    }
}

#[cfg(test)]
mod e4t01_symbolizer_tests {
    use super::symbolize;

    // A tiny address-sorted symbol table like a parsed System.map.
    fn table() -> Vec<(u64, String)> {
        vec![
            (0x8000_0000, "_start".to_string()),
            (0x8000_0100, "memcpy".to_string()),
            (0x8000_0200, "schedule".to_string()),
        ]
    }

    #[test]
    fn resolves_to_the_nearest_preceding_symbol() {
        let t = table();
        // Exactly on a symbol, and anywhere inside its span, resolves to that symbol.
        assert_eq!(symbolize(&t, 0x8000_0100), Some("memcpy"));
        assert_eq!(symbolize(&t, 0x8000_0140), Some("memcpy"));
        assert_eq!(symbolize(&t, 0x8000_01FF), Some("memcpy"));
        assert_eq!(symbolize(&t, 0x8000_0200), Some("schedule"));
        // Past the last symbol still attributes to it (no upper bound in a flat map).
        assert_eq!(symbolize(&t, 0x8000_9999), Some("schedule"));
    }

    #[test]
    fn a_pc_below_every_symbol_is_unknown() {
        let t = table();
        assert_eq!(symbolize(&t, 0x7FFF_FFFF), None);
        assert_eq!(symbolize(&[], 0x8000_0000), None);
    }
}

#[cfg(test)]
mod cli_config_tests {
    use super::BootArgs;
    use clap::{Args as _, Command, FromArgMatches};

    fn parse(args: &[&str]) -> BootArgs {
        let command = BootArgs::augment_args(Command::new("boot"));
        let matches = command
            .try_get_matches_from(args)
            .expect("boot arguments should parse");
        BootArgs::from_arg_matches(&matches).expect("boot config should parse")
    }

    #[test]
    fn icount_divider_defaults_to_ten_and_accepts_omarchy_sixty_four() {
        assert_eq!(parse(&["boot", "--kernel", "Image"]).icount_divider, 10);
        assert_eq!(
            parse(&["boot", "--kernel", "Image", "--icount-divider", "64"]).icount_divider,
            64
        );
    }

    #[test]
    fn icount_divider_rejects_zero() {
        let command = BootArgs::augment_args(Command::new("boot"));
        let error = command
            .try_get_matches_from(["boot", "--kernel", "Image", "--icount-divider", "0"])
            .expect_err("zero divider must be rejected");
        assert!(error.to_string().contains("nonzero"));
    }

    #[test]
    fn keyboard_burst_proof_is_opt_in_and_bounded() {
        assert_eq!(
            parse(&["boot", "--kernel", "Image", "--keyboard-proof"]).keyboard_proof_burst_pairs,
            None
        );
        assert_eq!(
            parse(&[
                "boot",
                "--kernel",
                "Image",
                "--keyboard-proof",
                "--keyboard-proof-burst-pairs",
                "64",
            ])
            .keyboard_proof_burst_pairs,
            Some(64)
        );
        for args in [
            vec![
                "boot",
                "--kernel",
                "Image",
                "--keyboard-proof-burst-pairs",
                "64",
            ],
            vec![
                "boot",
                "--kernel",
                "Image",
                "--keyboard-proof",
                "--keyboard-proof-burst-pairs",
                "0",
            ],
            vec![
                "boot",
                "--kernel",
                "Image",
                "--keyboard-proof",
                "--keyboard-proof-burst-pairs",
                "513",
            ],
        ] {
            assert!(
                BootArgs::augment_args(Command::new("boot"))
                    .try_get_matches_from(args)
                    .is_err()
            );
        }
    }
}

#[cfg(test)]
mod fp_share_sink_tests {
    use super::FpShareSink;
    use wasm_vm_core::trace::{HashSink, TraceRecord, TraceSink};

    #[test]
    fn composite_sink_counts_fp_and_hashes_the_same_records() {
        let records = [
            TraceRecord {
                pc: 0x8000,
                insn: 0x0000_0053,
                rd: Some((1, 7)),
                mem: None,
            },
            TraceRecord {
                pc: 0x8004,
                insn: 0x0000_0007,
                rd: Some((2, 9)),
                mem: None,
            },
            TraceRecord {
                pc: 0x8008,
                insn: 0x0000_0043,
                rd: Some((3, 11)),
                mem: None,
            },
            TraceRecord {
                pc: 0x800c,
                insn: 0x0000_0033,
                rd: Some((4, 13)),
                mem: None,
            },
            TraceRecord {
                pc: 0x8010,
                insn: 0x0000_0024,
                rd: None,
                mem: None,
            },
        ];
        let mut combined = FpShareSink::default();
        let mut expected_hash = HashSink::new();
        for record in &records {
            combined.retire(record);
            expected_hash.retire(record);
        }

        assert_eq!(combined.total, records.len() as u64);
        assert_eq!(combined.fp, 3);
        assert_eq!(combined.fp_ldst, 1);
        assert_eq!(combined.fp_compute, 2);
        assert_eq!(combined.opcode7[0x53], 1);
        assert_eq!(combined.op_fp_funct7[0], 1);
        assert_eq!(combined.fma_opcode7[0x43], 1);
        assert_eq!(combined.fma_opcode7[0x24], 0);
        assert_eq!(combined.trace_retired(), expected_hash.retired());
        assert_eq!(combined.trace_hash(), expected_hash.hash());
    }

    #[test]
    fn evidence_mode_matrix_marks_fp_histogram_as_record_based() {
        assert_eq!(
            super::evidence_mode(false, false, false),
            ("retirement-records", false)
        );
        assert_eq!(
            super::evidence_mode(false, true, false),
            ("jit-retired-counter-only", true)
        );
        assert_eq!(
            super::evidence_mode(false, false, true),
            ("display-retired-counter-only", true)
        );
        assert_eq!(
            super::evidence_mode(true, true, true),
            ("retirement-records", false)
        );
    }

    #[test]
    fn pc_instruction_histogram_is_bounded_and_counts_dropped_pairs() {
        let mut sink = FpShareSink::default();
        for index in 0..=FpShareSink::MAX_PAIR_HIST {
            sink.retire(&TraceRecord {
                pc: 0x8000 + index as u64 * 64,
                insn: 0x33,
                rd: None,
                mem: None,
            });
        }

        assert_eq!(sink.pair_hist.len(), FpShareSink::MAX_PAIR_HIST);
        assert_eq!(sink.pair_hist_dropped, 1);
        assert_eq!(sink.region64.len(), FpShareSink::MAX_REGION_HIST);
        assert_eq!(sink.region64_dropped, 1);
    }
}

#[cfg(all(test, feature = "gpu-trace"))]
mod display_workload_tests {
    use super::DisplayWorkload;

    #[test]
    fn finalist_profiles_bind_their_marker_and_typing_contracts() {
        assert_eq!(
            DisplayWorkload::profile("labwc"),
            Ok((
                "E5T16B",
                "E5_T16B_TYPING_TEXT",
                "E5_T16B_TYPING_TEXT_SHA256"
            ))
        );
        assert_eq!(
            DisplayWorkload::profile("weston"),
            Ok((
                "E5T16C",
                "E5_T16C_TYPING_TEXT",
                "E5_T16C_TYPING_TEXT_SHA256"
            ))
        );
        assert!(DisplayWorkload::profile("unknown").is_err());
    }
}

#[cfg(test)]
mod prep_tablet_click_tests {
    use super::parse_tablet_click;

    #[test]
    fn marker_and_pixels_map_to_the_tablet_axes() {
        assert_eq!(
            parse_tablet_click("WVM_PREP_TABLET_CLICK@640,420"),
            Some(("WVM_PREP_TABLET_CLICK".to_string(), 16_384, 17_203))
        );
        assert_eq!(parse_tablet_click("M@0,0"), Some(("M".to_string(), 0, 0)));
    }

    #[test]
    fn malformed_or_off_screen_specs_are_rejected() {
        for spec in ["@1,2", "M", "M@1", "M@x,2", "M@1280,0", "M@0,800", "M@-1,0"] {
            assert_eq!(parse_tablet_click(spec), None, "{spec}");
        }
    }
}
