//! # `jit-runtime` — E4-T10: the native compiled-block executor (wasmtime)
//!
//! Implements [`wasm_vm_core::jit::CompiledBlockExecutor`] with wasmtime. It closes the tier-up loop
//! for RV64I blocks: the `Machine` run loop hands nominated hot [`DecodedBlock`]s to
//! [`WasmtimeExecutor::install`] (which translates them with E4-T09's `translate_block` and compiles
//! the emitted module), and at each block boundary asks whether the current physical PC is compiled
//! before [`WasmtimeExecutor::execute`] runs it. The executor still returns `None` on a defensive
//! lookup miss, preserving the public guarded-execution contract.
//!
//! ## How guest state is presented to the compiled module (`docs/jit-architecture.md` §3)
//!
//! A translated block is a WASM function `run(state_base: i32) -> i32` that reads/writes guest
//! registers through fixed byte offsets into its module's linear memory (the `CpuState` region) and
//! reaches guest memory through two host imports `env.load` / `env.store`. On each [`Self::execute`]:
//!
//! 1. **Register sync-in.** The 32 guest x-registers are copied from `hart.regs` into the module's
//!    linear memory at [`abi::XREG_BASE`].
//! 2. **Bus wiring.** Raw pointers to the live [`Hart`] and [`SystemBus`] are stashed in the store
//!    data for the duration of the call; the `env.load`/`env.store` imports dereference them and call
//!    [`Hart::jit_load`]/[`Hart::jit_store`] — the interpreter's OWN translated + PMP-checked +
//!    bus-routed path — so a JIT load/store hits real guest RAM/MMIO with effects byte-identical to
//!    the interpreter. A faulting access sets a trap flag and unwinds the module call.
//! 3. **Run.** `run(0)` executes; the retire clock and interrupt sampling stay in the run loop
//!    (batched at the boundary, per E4-T05).
//! 4. **Sync-out / exit.** On a clean return the registers are copied back into `hart.regs` and the
//!    frozen exit protocol (`exit_pc` / `exit_reason` / `exit_info`) is read from linear memory. A
//!    recorded guest-memory fault commits its precise dirty-register prefix. An unexpected engine
//!    trap commits no module register image and fails closed after clearing the host pointers: once
//!    an imported access may have run, returning `None` would let the interpreter replay an MMIO or
//!    RAM side effect.
//!
//! The browser executor mirrors this contract with `WebAssembly.Module`; both executors expose the
//! same bounded host-side chaining and cache-lifecycle interface.

pub mod page_units;
use std::cell::Cell;
use std::collections::hash_map::RandomState;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{BuildHasher, Hasher};

use anyhow::anyhow;
use jit_translate::{Abi, block_uses_fp, first_untranslated, is_translatable, translate_batch};
use wasm_vm_core::decode::Instr;
use wasm_vm_core::dispatch::DecodedBlock;
use wasm_vm_core::hart::{Hart, Trap};

use wasm_vm_core::jit::{
    CHAIN_DEPTH_BUDGET_DEFAULT, CHAIN_DEPTH_HIST_LEN, ChainStats, CompiledBlockExecutor,
    EvictPolicy, ExitCode, JitCacheBudget, JitCacheStats, JitExit, TranslationCoverage,
    commit_module_state, prepare_module_state,
};
use wasm_vm_core::mmio::SystemBus;
use wasmtime::{Caller, Engine, Instance, Linker, Memory, Module, Store, TypedFunc};

/// Fast integer-key hasher for the JIT's private registries. Physical PCs and compact table ids are
/// integer identities, so paying SipHash's full byte-stream cost at every compiled-block boundary
/// is unnecessary. A per-executor secret is mixed into the integer before the SplitMix64 finalizer,
/// preventing a guest from precomputing SwissTable bucket/tag collisions against a public
/// permutation while retaining the two specialized one-word lookup paths.
struct JitKeyHasher(u64);

impl JitKeyHasher {
    #[inline]
    fn mix(mut value: u64) -> u64 {
        value ^= value >> 30;
        value = value.wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value ^= value >> 27;
        value = value.wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }
}

impl Hasher for JitKeyHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        // Production registries use only u64/u32 and hit the specialized methods below. Accumulate
        // generic chunks from the keyed current state so a future composite key cannot discard an
        // earlier `Hasher::write` call.
        let mut value = self.0;
        for &byte in bytes {
            value ^= u64::from(byte);
            value = value.wrapping_mul(0x0000_0100_0000_01b3);
        }
        self.0 = Self::mix(value);
    }

    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.0 = Self::mix(self.0 ^ value);
    }

    #[inline]
    fn write_u32(&mut self, value: u32) {
        self.0 = Self::mix(self.0 ^ u64::from(value));
    }
}

/// One randomized builder is created per executor and cloned into its four registries. RandomState
/// is consulted only here, never on the lookup hot path.
#[derive(Clone)]
struct JitBuildHasher {
    secret: u64,
}

impl Default for JitBuildHasher {
    fn default() -> Self {
        let random = RandomState::new();
        let mut seeder = random.build_hasher();
        seeder.write_u64(0x6a69_742d_6d61_7073);
        // Keep zero out of the key space so the public unkeyed permutation is never the live map,
        // without discarding a bit of entropy from ordinary seeds.
        let secret = match seeder.finish() {
            0 => 0xa076_1d64_78bd_642f,
            secret => secret,
        };
        Self { secret }
    }
}

impl BuildHasher for JitBuildHasher {
    type Hasher = JitKeyHasher;

    #[inline]
    fn build_hasher(&self) -> Self::Hasher {
        JitKeyHasher(self.secret)
    }
}

type JitMap<K, V> = HashMap<K, V, JitBuildHasher>;

thread_local! {
    /// Flag mailbox between `env.fp_op64` and the immediately following `env.fp_flags` call. A
    /// 64-bit FP result and its five flag bits do not fit one wasm `i64` return; the generated code
    /// always issues the two calls back to back on the calling thread, so a per-thread cell is
    /// exact (and parallel test threads cannot observe one another's flags).
    static FP_OP64_FLAGS: Cell<u8> = const { Cell::new(0) };
}

/// Diagnostic translation-coverage ledger (never architectural).
#[derive(Default)]
struct CoverageLedger {
    full_blocks: u64,
    partial_blocks: u64,
    rejected_blocks: u64,
    partial_exits: u64,
    first_unsupported: BTreeMap<&'static str, u64>,
}

impl CoverageLedger {
    fn note_translation(&mut self, block: &DecodedBlock) {
        match first_untranslated(block) {
            None => self.full_blocks += 1,
            Some((index, name)) => {
                if index == 0 {
                    self.rejected_blocks += 1;
                } else {
                    self.partial_blocks += 1;
                }
                *self.first_unsupported.entry(name).or_default() += 1;
            }
        }
    }

    fn snapshot(&self) -> TranslationCoverage {
        let mut first_unsupported: Vec<_> = self
            .first_unsupported
            .iter()
            .map(|(&name, &count)| (name, count))
            .collect();
        first_unsupported.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        TranslationCoverage {
            full_blocks: self.full_blocks,
            partial_blocks: self.partial_blocks,
            rejected_blocks: self.rejected_blocks,
            partial_exits: self.partial_exits,
            first_unsupported,
        }
    }
}

/// Store data: raw pointers to the live guest state, valid only for the duration of one `run` call
/// (set immediately before, cleared immediately after — the module never escapes the call, so the
/// pointers never dangle). `trapped` records whether a load/store import hit a bus fault.
struct HostCtx {
    hart: *mut Hart,
    bus: *mut SystemBus,
    /// E4-T12: the PRECISE trap a faulting load/store produced (cause + `mtval`), recorded by the
    /// import before it unwinds the module call. `None` means "no fault this call". This is what
    /// lets a mem fault side-exit precisely instead of re-interpreting the block from entry.
    trap: Option<Trap>,
}

impl HostCtx {
    const EMPTY: HostCtx = HostCtx {
        hart: std::ptr::null_mut(),
        bus: std::ptr::null_mut(),
        trap: None,
    };
}

/// One compiled block: its wasmtime instance handle, `run` entry, `CpuState` memory, source page
/// frame (for page-granular invalidation), and chaining/batch identity.
struct Compiled {
    run: TypedFunc<i32, i32>,
    mem: Memory,
    page_frame: u64,
    /// E4-T18: this block's stable table index (its funcref-table slot in the browser form; here the
    /// identity a link-slot stores). Freed on invalidation so the entry is never called after death.
    table_index: u32,
    /// E4-T18: base into [`WasmtimeExecutor::slots`] of this block's outgoing link-slots.
    slot_base: u32,
    /// E4-T18: number of outgoing link-slots (2 for a conditional branch — taken + not-taken —
    /// else 1). A dynamic-target `jalr`/single-successor still has 1 slot but it is never linked.
    nslots: u8,
    /// E4-T19: the batch (WASM Module/Instance) this block was compiled into. All blocks sharing a
    /// `batch_id` share one Module, one Instance, and one linear memory. On a page-granular SMC
    /// invalidation touching ANY member, the WHOLE batch is retired (the documented option — no stale
    /// intra-batch direct call can survive because the module is dropped atomically).
    batch_id: u32,
    /// Whether this block's generated code can touch FP state (`jit_translate::block_uses_fp`).
    /// Blocks that cannot skip the FPR-image / FP-control transfer entirely.
    uses_fp: bool,
}

/// E4-T19 instance-registry entry: one live WASM Module/Instance holding `members.len()` compiled
/// block functions, with an estimated live-byte cost (emitted code + a fixed per-instance overhead).
struct Batch {
    /// Physical entry PCs of the blocks compiled into this module.
    members: Vec<u64>,
    /// Estimated bytes held live by this Module+Instance (accounting for E4-T20 budgets).
    est_bytes: u64,
    /// E4-T20: coarse tick of the most recent execution of ANY member — the batch-LRU key. Stamped
    /// at each dispatch entry into a member (`execute`); chained execution updates it lazily.
    last_tick: u64,
    /// The Wasmtime store owns the instances and memories for this batch. Keeping one store per
    /// batch makes the registry's eviction unit real on native: dropping a batch releases its
    /// instances instead of leaving every evicted module resident in one process-long store.
    store: Store<HostCtx>,
    /// The `FRegs` mutation stamp the FPR image in this batch's (shared, private) state memory
    /// currently mirrors, so an FP block re-entering the batch skips the 256-byte FPR copy while
    /// the hart's FP registers are unchanged. Host-only cache; `None` forces a full copy.
    fp_image: Option<(u64, u64)>,
}

/// E4-T19 registry estimate: fixed per-Instance overhead beyond the emitted code bytes — dominated by
/// the module's one-page (64 KiB) `CpuState` linear memory plus wasmtime instance metadata. A coarse
/// but consistent native estimate; the browser cross-check (performance.memory) is dev debt.
const INSTANCE_OVERHEAD_BYTES: u64 = 64 * 1024;

/// Native default translation-cache budget. The shared [`JitCacheBudget::DEFAULT`] (256 modules /
/// 32 MiB estimated) is sized for the browser's per-instance engine cliff. Native wasmtime has no
/// such cliff, and at that cap real boots thrash the batch LRU: steady-state compilation trickles
/// in as small modules (~12 blocks each), so ~250 modules hold only ~3-4k hot blocks and evicted
/// hot blocks are recompiled over and over (busybox boot: 11k retranslations; Alpine: 253k,
/// ~92% of all installs). The estimate charges each module its full 64 KiB state memory although
/// only the handoff page is ever touched, so the byte budget is scaled with the module count.
/// Eviction policy and every eviction obligation are unchanged; this only moves the high-water
/// marks. The JIT is timing-transparent, so no guest-visible behaviour depends on these numbers.
pub const NATIVE_JIT_BUDGET: JitCacheBudget = JitCacheBudget {
    code_bytes: 512 * 1024 * 1024,
    max_batches: 4096,
    table_slots: 4096 * 128,
    metadata_bytes: 64 * 1024 * 1024,
};

/// E4-T19 default batching K (`docs/jit-architecture.md` §7 D9/D10: ~64 blocks/module). UA-probed in
/// the browser; the native default and the single override knob ([`WasmtimeExecutor::set_batch_size`])
/// live here.
pub const DEFAULT_BATCH_SIZE: usize = 64;

/// E4-T18: the dispatch-stub sentinel a link-slot holds when NOT linked to a successor — reading it
/// means "return to the dispatch loop". (In the browser in-wasm form this is the funcref-table index
/// of the dispatch stub; here it is an out-of-band marker.)
const STUB: u32 = u32::MAX;

/// The native wasmtime-backed [`CompiledBlockExecutor`].
pub struct WasmtimeExecutor {
    engine: Engine,
    linker: Linker<HostCtx>,
    blocks: JitMap<u64, Compiled>,
    executed_blocks: u64,
    retired_via_jit: u64,
    // ── E4-T18 chaining state ──
    /// A/B flag; on by default so the JIT chains once armed.
    chaining: bool,
    /// Max links per chain before a mandatory dispatch return.
    chain_depth_budget: u32,
    /// The link-slot array (the "fixed linear-memory array" of the design; here a `Vec`). Each slot
    /// holds a successor's `table_index` or [`STUB`]. Indexed by `slot_base + edge`.
    slots: Vec<u32>,
    /// Table index → the physical entry PC of the live block that owns it (`None` = freed).
    table: Vec<Option<u64>>,
    /// Physical entry PC → table index, for the live blocks (mirrors `table`).
    phys_to_index: JitMap<u64, u32>,
    /// Incoming-edge map: target table index → the slot indices that currently point at it. This is
    /// what unlink walks to restore stubs on invalidation; pruned as links are cut.
    incoming: JitMap<u32, Vec<u32>>,
    /// Free lists so table indices and slot ranges are reused after invalidation (bounds growth
    /// under eviction/SMC churn). Slot ranges are size-classed (1 or 2).
    free_table: Vec<u32>,
    free_slots1: Vec<u32>,
    free_slots2: Vec<u32>,
    stats: ChainStats,
    // ── E4-T19 batching + instance registry ──
    /// The batching knob K (max blocks packed into one module).
    batch_size: usize,
    /// Live Modules/Instances by id — the instance registry.
    batches: JitMap<u32, Batch>,
    /// Monotonic batch-id allocator.
    next_batch_id: u32,
    // ── E4-T20 budgets + eviction ──
    /// The translation-cache budget enforced at install time.
    budget: JitCacheBudget,
    /// The active eviction policy (A/B flag).
    policy: EvictPolicy,
    /// Coarse execution tick — the batch-LRU clock, advanced once per `execute`.
    clock: u64,
    /// Eviction/invalidation generation (E4-T08); bumped by every `evict_batch`/flush.
    generation: u64,
    /// Physical entry PCs that have been EVICTED and not yet re-installed — the re-translation
    /// (thrash) detector: installing a block whose phys is in this set counts one re-translation.
    evicted_phys: HashSet<u64>,
    /// Cumulative budget-driven batch evictions.
    evictions: u64,
    /// Cumulative full generational-flush events.
    flushes: u64,
    /// Cumulative blocks recompiled after eviction (thrash numerator).
    retranslations: u64,
    /// Cumulative blocks installed (thrash denominator).
    installs: u64,
    /// Physical entry PCs evicted since the last [`Self::take_evicted`] drain — fed back to block
    /// discovery so an evicted-but-hot block is re-nominated (E4-T20 AC3).
    newly_evicted: Vec<u64>,
    /// Translation-coverage diagnostics (`--jit` stats).
    coverage: CoverageLedger,
}

impl Default for WasmtimeExecutor {
    fn default() -> Self {
        Self::new()
    }
}

impl WasmtimeExecutor {
    /// Build a fresh executor: one engine + one linker whose `env.load`/`env.store` imports bridge
    /// to the live guest through the store data, and one store shared by every compiled block.
    pub fn new() -> Self {
        let engine = Engine::default();
        let mut linker: Linker<HostCtx> = Linker::new(&engine);
        linker
            .func_wrap(
                "env",
                "load",
                |mut caller: Caller<'_, HostCtx>, addr: i64, kind: i32| -> anyhow::Result<i64> {
                    let (hart, bus) = {
                        let c = caller.data();
                        (c.hart, c.bus)
                    };
                    // SAFETY: `hart`/`bus` are set to live `&mut` borrows for the enclosing `run`
                    // call and cleared after; the module is single-threaded and cannot re-enter, so
                    // there is exactly one live mutable use at a time.
                    let hart = unsafe { &mut *hart };
                    let bus = unsafe { &mut *bus };
                    match hart.jit_load(bus, addr as u64, kind) {
                        Ok(v) => Ok(v),
                        Err(t) => {
                            // Record the PRECISE trap and unwind: `execute` reads it back and
                            // delivers the trap from the block's already-written-back state.
                            caller.data_mut().trap = Some(t);
                            Err(anyhow!("jit load fault"))
                        }
                    }
                },
            )
            .expect("register env.load");
        linker
            .func_wrap(
                "env",
                "store",
                |mut caller: Caller<'_, HostCtx>,
                 addr: i64,
                 val: i64,
                 width: i32|
                 -> anyhow::Result<()> {
                    let (hart, bus) = {
                        let c = caller.data();
                        (c.hart, c.bus)
                    };
                    // SAFETY: see `env.load` above.
                    let hart = unsafe { &mut *hart };
                    let bus = unsafe { &mut *bus };
                    match hart.jit_store(bus, addr as u64, val, width) {
                        Ok(()) => Ok(()),
                        Err(t) => {
                            caller.data_mut().trap = Some(t);
                            Err(anyhow!("jit store fault"))
                        }
                    }
                },
            )
            .expect("register env.store");
        // E4-T14: the A-extension imports. Each bridges to the interpreter's OWN atomic +
        // reservation code (`Hart::jit_amo/jit_lr/jit_sc`) through the same live-guest pointers
        // env.load/env.store use — byte-identical semantics and a single shared `resv` state, so a
        // JIT/interpreter tier switch mid-LR/SC stays coherent. A fault records the precise trap and
        // unwinds the module, exactly like env.load/env.store.
        linker
            .func_wrap(
                "env",
                "amo",
                |mut caller: Caller<'_, HostCtx>,
                 addr: i64,
                 val: i64,
                 op: i32,
                 width: i32|
                 -> anyhow::Result<i64> {
                    let (hart, bus) = {
                        let c = caller.data();
                        (c.hart, c.bus)
                    };
                    // SAFETY: see env.load above.
                    let hart = unsafe { &mut *hart };
                    let bus = unsafe { &mut *bus };
                    match hart.jit_amo(bus, addr as u64, val, op, width) {
                        Ok(v) => Ok(v),
                        Err(t) => {
                            caller.data_mut().trap = Some(t);
                            Err(anyhow!("jit amo fault"))
                        }
                    }
                },
            )
            .expect("register env.amo");
        linker
            .func_wrap(
                "env",
                "lr",
                |mut caller: Caller<'_, HostCtx>, addr: i64, width: i32| -> anyhow::Result<i64> {
                    let (hart, bus) = {
                        let c = caller.data();
                        (c.hart, c.bus)
                    };
                    // SAFETY: see env.load above.
                    let hart = unsafe { &mut *hart };
                    let bus = unsafe { &mut *bus };
                    match hart.jit_lr(bus, addr as u64, width) {
                        Ok(v) => Ok(v),
                        Err(t) => {
                            caller.data_mut().trap = Some(t);
                            Err(anyhow!("jit lr fault"))
                        }
                    }
                },
            )
            .expect("register env.lr");
        linker
            .func_wrap(
                "env",
                "sc",
                |mut caller: Caller<'_, HostCtx>,
                 addr: i64,
                 val: i64,
                 width: i32|
                 -> anyhow::Result<i64> {
                    let (hart, bus) = {
                        let c = caller.data();
                        (c.hart, c.bus)
                    };
                    // SAFETY: see env.load above.
                    let hart = unsafe { &mut *hart };
                    let bus = unsafe { &mut *bus };
                    match hart.jit_sc(bus, addr as u64, val, width) {
                        Ok(v) => Ok(v),
                        Err(t) => {
                            caller.data_mut().trap = Some(t);
                            Err(anyhow!("jit sc fault"))
                        }
                    }
                },
            )
            .expect("register env.sc");
        linker
            .func_wrap("env", "fp_arith_s", |a: i32, b: i32, mul: i32, rm: i32| {
                wasm_vm_core::jit::fp_arith_s(a as u32, b as u32, mul != 0, rm as u8) as i64
            })
            .expect("register env.fp_arith_s");
        linker
            .func_wrap("env", "fp_from_int_s", |value: i64, width: i32, rm: i32| {
                wasm_vm_core::jit::fp_from_int_s(value as u64, width as u8, rm as u8) as i64
            })
            .expect("register env.fp_from_int_s");
        linker
            .func_wrap(
                "env",
                "fp_to_word_s",
                |bits: i32, unsigned: i32, rm: i32| {
                    wasm_vm_core::jit::fp_to_word_s(bits as u32, unsigned != 0, rm as u8) as i64
                },
            )
            .expect("register env.fp_to_word_s");
        linker
            .func_wrap("env", "fp_div_s", |a: i32, b: i32, rm: i32| {
                wasm_vm_core::jit::fp_div_s(a as u32, b as u32, rm as u8) as i64
            })
            .expect("register env.fp_div_s");
        linker
            .func_wrap("env", "fp_fmadd_s", |a: i32, b: i32, c: i32, rm: i32| {
                wasm_vm_core::jit::fp_fmadd_s(a as u32, b as u32, c as u32, rm as u8) as i64
            })
            .expect("register env.fp_fmadd_s");
        // Generic F/D helpers (full F/D coverage). Pure functions of their operands; the 64-bit
        // form parks its flags in the per-thread mailbox read by `env.fp_flags`.
        linker
            .func_wrap(
                "env",
                "fp_op32",
                |op: i32, a: i64, b: i64, c: i64, rm: i32| -> i64 {
                    wasm_vm_core::jit::fp_op32(op as u32, a as u64, b as u64, c as u64, rm as u8)
                        as i64
                },
            )
            .expect("register env.fp_op32");
        linker
            .func_wrap(
                "env",
                "fp_op64",
                |op: i32, a: i64, b: i64, c: i64, rm: i32| -> i64 {
                    let (bits, flags) = wasm_vm_core::jit::fp_op64(
                        op as u32, a as u64, b as u64, c as u64, rm as u8,
                    );
                    FP_OP64_FLAGS.with(|mailbox| mailbox.set(flags));
                    bits as i64
                },
            )
            .expect("register env.fp_op64");
        linker
            .func_wrap("env", "fp_flags", || -> i32 {
                i32::from(FP_OP64_FLAGS.with(Cell::get))
            })
            .expect("register env.fp_flags");
        let registry_hasher = JitBuildHasher::default();
        WasmtimeExecutor {
            engine,
            linker,
            blocks: JitMap::with_hasher(registry_hasher.clone()),
            executed_blocks: 0,
            retired_via_jit: 0,
            chaining: true,
            chain_depth_budget: CHAIN_DEPTH_BUDGET_DEFAULT,
            slots: Vec::new(),
            table: Vec::new(),
            phys_to_index: JitMap::with_hasher(registry_hasher.clone()),
            incoming: JitMap::with_hasher(registry_hasher.clone()),
            free_table: Vec::new(),
            free_slots1: Vec::new(),
            free_slots2: Vec::new(),
            stats: ChainStats::default(),
            batch_size: DEFAULT_BATCH_SIZE,
            batches: JitMap::with_hasher(registry_hasher),
            next_batch_id: 0,
            budget: NATIVE_JIT_BUDGET,
            policy: EvictPolicy::default(),
            clock: 0,
            generation: 0,
            evicted_phys: HashSet::new(),
            evictions: 0,
            flushes: 0,
            retranslations: 0,
            installs: 0,
            newly_evicted: Vec::new(),
            coverage: CoverageLedger::default(),
        }
    }

    /// E4-T20: estimated metadata bytes — the link-slot array, the block table, and the
    /// incoming-edge map. Coarse but consistent (matches the budget's `metadata_bytes` meaning).
    fn metadata_bytes_est(&self) -> u64 {
        let slots = (self.slots.len() * 4) as u64;
        let table = (self.table.len() * 8) as u64;
        let incoming: u64 = self.incoming.values().map(|v| (v.len() * 4) as u64).sum();
        slots + table + incoming
    }

    /// E4-T20: pick the least-recently-executed batch (smallest `last_tick`) — the batch-LRU victim.
    fn lru_victim(&self) -> Option<u32> {
        self.batches
            .iter()
            .min_by_key(|(id, b)| (b.last_tick, **id))
            .map(|(id, _)| *id)
    }

    /// E4-T20 — THE eviction correctness core. A SINGLE ordered path that discharges every eviction
    /// obligation for one batch, in this DOCUMENTED order (`docs/jit-architecture.md` §5 eviction
    /// row); both policies and the directed AC3 hook call exactly this. Ordering is load-bearing:
    /// edges MUST be unlinked before the table entry is freed, or a live link-slot could reach a
    /// freed/re-used table slot (the ordering attack in the ticket's adversarial §2).
    ///
    /// 1. **Unlink incoming + outgoing edges** (E4-T18): `remove_block` restores the dispatch stub in
    ///    every incoming slot from live predecessors AND clears this block's own outgoing slots.
    /// 2. **Uninstall the table entry / slot range** (E4-T18): `remove_block` frees the table index
    ///    and slot range so no `call_indirect` can reach the dead block.
    /// 3. **Clear the SMC page registration** (E4-T17): dropping the block from `self.blocks` removes
    ///    its `page_frame` membership, so a later `invalidate_page` no longer scans it.
    /// 4. **Drop the Instance references + decrement the registry** (`batches.remove`). The wasm
    ///    Instance memory itself is freed only when the Store drops — the GC reality the budget
    ///    accounts for with OUR byte estimate, never observed engine memory.
    /// 5. **Bump the generation** (E4-T08) so any stale cached reference is refused.
    ///
    /// Post-conditions (debug-asserted): the batch is gone; no evicted member is live or in the
    /// table map; and NO live link-slot points into any of the evicted members' (now-freed) table
    /// indices.
    fn evict_batch(&mut self, batch_id: u32) -> bool {
        let Some(b) = self.batches.remove(&batch_id) else {
            return false;
        };
        let members = b.members;
        // Capture the members' table indices BEFORE unlink, for the post-condition scan.
        #[cfg(debug_assertions)]
        let dead_tis: Vec<u32> = members
            .iter()
            .filter_map(|p| self.phys_to_index.get(p).copied())
            .collect();
        // Steps 1–3 per member, in order, via the audited E4-T18 unlink core.
        for &phys in &members {
            self.remove_block(phys);
            // Step: retranslation bookkeeping — this block may come back hot later.
            self.evicted_phys.insert(phys);
            // Feed the evicted PC back to discovery (via the run loop) so it can be re-nominated.
            self.newly_evicted.push(phys);
        }
        // Step 4: registry decrement already done by `batches.remove` above.
        // Step 5: bump the generation.
        self.generation = self.generation.wrapping_add(1);
        self.evictions += 1;
        // Post-conditions.
        debug_assert!(!self.batches.contains_key(&batch_id));
        #[cfg(debug_assertions)]
        {
            for &phys in &members {
                debug_assert!(
                    !self.blocks.contains_key(&phys),
                    "evicted member still live in block cache"
                );
                debug_assert!(
                    !self.phys_to_index.contains_key(&phys),
                    "evicted member still in table map"
                );
            }
            debug_assert!(
                self.slots.iter().all(|s| !dead_tis.contains(s)),
                "a live link-slot still points into the evicted batch (unlink/uninstall ordering bug)"
            );
        }
        true
    }

    /// E4-T20: enforce the budget for a would-be install of `incoming_bytes` and `incoming_batches`
    /// new batches. If any dimension would cross its high-water mark, evict per the active policy
    /// down to the low-water mark (hysteresis) so admission does not immediately re-trigger.
    fn enforce_budget(&mut self, incoming_bytes: u64, incoming_batches: usize) {
        let bud = self.budget;
        let over_high = |s: &Self| {
            s.batches.len() + incoming_batches > bud.max_batches
                || s.estimated_bytes() + incoming_bytes > bud.code_bytes
                || s.table.len() > bud.table_slots
                || s.metadata_bytes_est() > bud.metadata_bytes
        };
        if !over_high(self) {
            return;
        }
        match self.policy {
            EvictPolicy::Flush => {
                // Full generational flush (QEMU tb_flush): drop the whole cache through the one
                // ordered path, then it is a single flush event.
                let ids: Vec<u32> = self.batches.keys().copied().collect();
                for id in ids {
                    self.evict_batch(id);
                }
                self.flushes += 1;
            }
            EvictPolicy::BatchLru => {
                // Evict the least-recently-executed batch repeatedly down to the low-water mark
                // (75% of each budget), always leaving room for the incoming batch.
                let low_batches = ((bud.max_batches * 3) / 4)
                    .min(bud.max_batches.saturating_sub(incoming_batches));
                let low_bytes = (bud.code_bytes / 4) * 3;
                while !self.batches.is_empty()
                    && (self.batches.len() + incoming_batches > low_batches
                        || self.estimated_bytes() + incoming_bytes > low_bytes
                        || self.table.len() > bud.table_slots
                        || self.metadata_bytes_est() > bud.metadata_bytes)
                {
                    let Some(victim) = self.lru_victim() else {
                        break;
                    };
                    self.evict_batch(victim);
                }
            }
        }
    }

    /// E4-T19: retire an entire batch (Module/Instance) — remove every member block (E4-T18 unlink so
    /// no live slot points into or out of it) and drop the registry entry. The unit of SMC/eviction
    /// invalidation, so a stale intra-batch direct call can never run dead bytes: the whole module
    /// goes at once.
    fn retire_batch(&mut self, batch_id: u32) {
        if let Some(b) = self.batches.remove(&batch_id) {
            for phys in b.members {
                self.remove_block(phys);
            }
        }
    }

    /// E4-T18: how many outgoing link-slots a block needs — 2 for a conditional branch (taken +
    /// not-taken edges are both statically known), else 1.
    fn nslots_for(block: &DecodedBlock) -> u8 {
        match block.ops.last().map(|o| &o.instr) {
            Some(
                Instr::Beq { .. }
                | Instr::Bne { .. }
                | Instr::Blt { .. }
                | Instr::Bge { .. }
                | Instr::Bltu { .. }
                | Instr::Bgeu { .. },
            ) => 2,
            _ => 1,
        }
    }

    /// E4-T18: allocate a table index + a stub-initialized slot range for a freshly compiled block,
    /// registering it in `table`/`phys_to_index`. Reuses freed entries first.
    fn alloc_block(&mut self, phys: u64, nslots: u8) -> (u32, u32) {
        let table_index = self.free_table.pop().unwrap_or_else(|| {
            let i = self.table.len() as u32;
            self.table.push(None);
            i
        });
        self.table[table_index as usize] = Some(phys);
        self.phys_to_index.insert(phys, table_index);
        let free = if nslots == 1 {
            &mut self.free_slots1
        } else {
            &mut self.free_slots2
        };
        let slot_base = match free.pop() {
            Some(b) => {
                for e in 0..u32::from(nslots) {
                    self.slots[(b + e) as usize] = STUB;
                }
                b
            }
            None => {
                let b = self.slots.len() as u32;
                for _ in 0..nslots {
                    self.slots.push(STUB);
                }
                b
            }
        };
        (table_index, slot_base)
    }

    /// E4-T18 unlink core: remove the block at `phys` and PROVABLY cut every edge touching it —
    /// restore the dispatch stub in every incoming slot (from live predecessors) AND clear this
    /// block's own outgoing slots (pruning their targets' incoming lists), then free its table index
    /// and slot range. After this returns no live slot points into (or out of) the dead block.
    fn remove_block(&mut self, phys: u64) {
        let Some(c) = self.blocks.remove(&phys) else {
            return;
        };
        let di = c.table_index;
        // 1. Every slot that pointed AT this dead block → stub.
        if let Some(incoming) = self.incoming.remove(&di) {
            for s in incoming {
                if self.slots[s as usize] != STUB {
                    self.slots[s as usize] = STUB;
                    self.stats.links_cut += 1;
                }
            }
        }
        // 2. This block's own outgoing slots → stub, pruning the target's incoming list.
        for e in 0..u32::from(c.nslots) {
            let s = c.slot_base + e;
            let cur = self.slots[s as usize];
            if cur != STUB {
                if let Some(v) = self.incoming.get_mut(&cur) {
                    v.retain(|x| *x != s);
                }
                self.slots[s as usize] = STUB;
                self.stats.links_cut += 1;
            }
        }
        // 3. Free the table entry + slot range so a call can never reach the dead block again.
        self.table[di as usize] = None;
        self.phys_to_index.remove(&phys);
        self.free_table.push(di);
        if c.nslots == 1 {
            self.free_slots1.push(c.slot_base);
        } else {
            self.free_slots2.push(c.slot_base);
        }
    }
}

impl CompiledBlockExecutor for WasmtimeExecutor {
    fn install(&mut self, block: &DecodedBlock) {
        // A lone block is a one-function batch — route through the same path so the registry, the
        // per-function export naming, and the batch retirement invariant all stay consistent.
        self.install_batch(std::slice::from_ref(block), &[[None, None]]);
    }

    fn install_batch(&mut self, blocks: &[DecodedBlock], intra: &[[Option<usize>; 2]]) {
        debug_assert_eq!(blocks.len(), intra.len());
        // Drop already-compiled members (dedup) and blocks whose first op cannot be translated,
        // then re-index the intra edges onto the kept set. Filtering the untranslatable members
        // up front keeps the rest of the group in ONE module instead of failing the whole batch
        // into one-block modules (the batch registry is the eviction unit).
        let keep: Vec<usize> = (0..blocks.len())
            .filter(|&i| !self.blocks.contains_key(&blocks[i].phys_start))
            .filter(|&i| {
                let translatable = is_translatable(&blocks[i]);
                if !translatable {
                    self.coverage.note_translation(&blocks[i]);
                }
                translatable
            })
            .collect();
        if keep.is_empty() {
            return;
        }
        let mut new_local = vec![None; blocks.len()];
        for (nl, &oi) in keep.iter().enumerate() {
            new_local[oi] = Some(nl);
        }
        let kept_blocks: Vec<DecodedBlock> = keep.iter().map(|&i| blocks[i].clone()).collect();
        let kept_intra: Vec<[Option<usize>; 2]> = keep
            .iter()
            .map(|&i| {
                let mut e = [None, None];
                for k in 0..2 {
                    // An edge that pointed at a now-dropped (already-compiled) member becomes a
                    // cross-batch edge (dispatch / funcref link), which is always correct.
                    e[k] = intra[i][k].and_then(|t| new_local.get(t).copied().flatten());
                }
                e
            })
            .collect();

        let bytes = match translate_batch(&kept_blocks, &Abi::FROZEN, &kept_intra) {
            Ok(b) => b,
            Err(_) => {
                // An out-of-scope op failed the whole group. Fall back to installing each member as
                // its own one-block module; a member that is itself untranslatable is simply skipped.
                if kept_blocks.len() > 1 {
                    for b in &kept_blocks {
                        self.install_batch(std::slice::from_ref(b), &[[None, None]]);
                    }
                }
                return;
            }
        };
        // E4-T20: enforce the budget BEFORE admitting the new batch, so eviction makes room for it
        // (rather than evicting the batch we just installed). One batch of `est_bytes` incoming.
        let est_bytes = bytes.len() as u64 + INSTANCE_OVERHEAD_BYTES;
        self.enforce_budget(est_bytes, 1);
        let module = match Module::new(&self.engine, &bytes) {
            Ok(m) => m,
            Err(_) => return,
        };
        // Each batch owns a separate Store so dropping the batch actually drops its instances and
        // memories. A single executor-wide Store would retain every evicted instance until the JIT
        // itself was destroyed, defeating E4-T20's live-module budget under K=1.
        let mut store = Store::new(&self.engine, HostCtx::EMPTY);
        let instance: Instance = match self.linker.instantiate(&mut store, &module) {
            Ok(i) => i,
            Err(_) => return,
        };
        let mem = match instance.get_memory(&mut store, "mem") {
            Some(m) => m,
            None => return,
        };
        let batch_id = self.next_batch_id;
        self.next_batch_id = self.next_batch_id.wrapping_add(1);
        let mut members = Vec::with_capacity(kept_blocks.len());
        for (nl, b) in kept_blocks.iter().enumerate() {
            let name = format!("run{nl}");
            let run = match instance.get_typed_func::<i32, i32>(&mut store, &name) {
                Ok(f) => f,
                Err(_) => continue,
            };
            // E4-T20: thrash accounting — a block coming back after having been evicted is a
            // re-translation.
            if self.evicted_phys.remove(&b.phys_start) {
                self.retranslations += 1;
            }
            self.installs += 1;
            self.coverage.note_translation(b);
            let nslots = Self::nslots_for(b);
            let (table_index, slot_base) = self.alloc_block(b.phys_start, nslots);
            self.blocks.insert(
                b.phys_start,
                Compiled {
                    run,
                    mem,
                    page_frame: b.page_frame,
                    table_index,
                    slot_base,
                    nslots,
                    batch_id,
                    uses_fp: block_uses_fp(b),
                },
            );
            members.push(b.phys_start);
        }
        if members.is_empty() {
            return;
        }
        // Registry accounting: emitted code bytes + one fixed per-instance overhead per module.
        self.batches.insert(
            batch_id,
            Batch {
                members,
                est_bytes,
                last_tick: self.clock,
                store,
                fp_image: None,
            },
        );
    }

    fn set_batch_size(&mut self, k: usize) {
        self.batch_size = k.max(1);
    }

    fn batch_size(&self) -> usize {
        self.batch_size
    }

    fn module_count(&self) -> usize {
        self.batches.len()
    }

    fn estimated_bytes(&self) -> u64 {
        self.batches.values().map(|b| b.est_bytes).sum()
    }

    fn is_compiled(&self, phys_pc: u64) -> bool {
        self.blocks.contains_key(&phys_pc)
    }

    fn execute(&mut self, phys_pc: u64, hart: &mut Hart, bus: &mut SystemBus) -> Option<JitExit> {
        // Borrow the registries field-by-field so the compiled entry is called in place (no
        // per-dispatch `TypedFunc` clone, whose type-registration refcount churn showed up in
        // profiles) while its batch's store is borrowed mutably.
        let Self {
            blocks,
            batches,
            clock,
            executed_blocks,
            coverage,
            ..
        } = self;
        let compiled = blocks.get(&phys_pc)?;
        let batch = batches.get_mut(&compiled.batch_id)?;
        // E4-T20: stamp the batch-LRU clock at this dispatch entry (chained execution updates the
        // owning batch's tick lazily, on each re-entry through `execute`).
        *clock = clock.wrapping_add(1);
        batch.last_tick = *clock;
        let mem = compiled.mem;
        let uses_fp = compiled.uses_fp;
        // Marshal the integer registers and the guest VIRTUAL entry PC (plus, for FP blocks, the
        // FP control word and — only when changed — the FPR image) straight into the batch's
        // private state memory. Under paging `phys_pc` differs from this virtual PC; generated
        // code derives every guest-visible address from the value in the state memory.
        prepare_module_state(
            mem.data_mut(&mut batch.store),
            hart,
            uses_fp.then_some(&mut batch.fp_image),
        );
        // Present the live guest to the load/store imports for the duration of the call.
        {
            let ctx = batch.store.data_mut();
            ctx.hart = hart as *mut Hart;
            ctx.bus = bus as *mut SystemBus;
            ctx.trap = None;
        }
        let call = compiled.run.call(&mut batch.store, 0);
        // Clear the pointers before doing anything else (they must never outlive the borrows), and
        // take the precise trap (if a load/store faulted) out of the context.
        let fault = {
            let ctx = batch.store.data_mut();
            ctx.hart = std::ptr::null_mut();
            ctx.bus = std::ptr::null_mut();
            ctx.trap.take()
        };
        let code = match call {
            Ok(c) => c,
            Err(error) => {
                // The block unwound. If it was a PRECISE memory fault (E4-T12), deliver it exactly:
                // the translator wrote back every dirty register AND `exit_pc = faulting PC` BEFORE
                // the access (§4), so the module's CpuState region holds architecturally-precise
                // registers as of the prior instruction and `exit_pc` is the faulting PC. Sync those
                // back and hand the interpreter-produced Trap to the run loop — NO re-interpretation
                // from entry, so any earlier committing side-effect (an MMIO store) is never
                // re-executed (the MMIO-write-then-fault double-execute corner E4-T10 flagged).
                let Some(trap) = fault else {
                    // The module call was attempted, so an import may already have committed RAM,
                    // MMIO, or reservation state. `None` is reserved for the lookup miss above;
                    // returning it here would make the core interpret the block from entry and
                    // duplicate that side effect. HostCtx was cleared before this branch, so fail
                    // closed without committing the module's register image.
                    panic!("unexpected compiled-block engine trap after dispatch: {error}");
                };
                let exit = commit_module_state(
                    mem.data(&batch.store),
                    hart,
                    uses_fp.then_some(&mut batch.fp_image),
                );
                *executed_blocks += 1;
                return Some(JitExit {
                    code: ExitCode::Trap,
                    next_pc: exit.next_pc,
                    exit_info: trap.cause as u64,
                    trap: Some(trap),
                    retired: 0,
                });
            }
        };
        // Commit the returned registers (and, for FP blocks, the executed FPR writes and flags)
        // straight from the state memory and read the frozen exit header.
        let exit = commit_module_state(
            mem.data(&batch.store),
            hart,
            uses_fp.then_some(&mut batch.fp_image),
        );
        // The return value is the authoritative exit code; `exit_reason` in memory mirrors it.
        debug_assert_eq!(code, exit.reason);
        *executed_blocks += 1;
        let code = ExitCode::from_i32(code);
        if code == ExitCode::CallInterp {
            coverage.partial_exits += 1;
        }
        Some(JitExit {
            code,
            next_pc: exit.next_pc,
            exit_info: exit.exit_info,
            trap: None,
            retired: 0,
        })
    }

    fn invalidate_all(&mut self) {
        // E4-T18: tear down every live link (count them cut) then drop all chaining state. The
        // stats counters persist so an A/B report survives a whole-cache flush.
        let live_links = self.slots.iter().filter(|&&s| s != STUB).count() as u64;
        self.stats.links_cut += live_links;
        self.blocks.clear();
        self.slots.clear();
        self.table.clear();
        self.phys_to_index.clear();
        self.incoming.clear();
        self.free_table.clear();
        self.free_slots1.clear();
        self.free_slots2.clear();
        self.batches.clear();
        // E4-T20: a whole-cache flush bumps the generation and clears the post-eviction
        // re-translation tracking (those blocks are gone by reset/fence.i, not by budget churn).
        self.generation = self.generation.wrapping_add(1);
        self.evicted_phys.clear();
    }

    fn invalidate_page(&mut self, frame: u64) {
        // E4-T19: a page-granular SMC store retires every member on the dirty page. If a compile
        // batch also contains disconnected members from other pages, retain those members and the
        // shared Module/Instance: `intra_edges_for_group` only creates direct calls for static edges
        // on the same page, so no surviving function can directly call a removed function. The
        // batch is dropped atomically when all of its members are on the invalidated page. In both
        // cases `remove_block` restores incoming links and clears dynamic targets before any table
        // entry is freed.
        let dead_batches: Vec<u32> = {
            let mut ids: Vec<u32> = self
                .blocks
                .values()
                .filter(|c| c.page_frame == frame)
                .map(|c| c.batch_id)
                .collect();
            ids.sort_unstable();
            ids.dedup();
            ids
        };
        for bid in dead_batches {
            let all_members_dead = self
                .blocks
                .values()
                .filter(|c| c.batch_id == bid)
                .all(|c| c.page_frame == frame);
            if all_members_dead {
                self.retire_batch(bid);
                continue;
            }

            let dead_members: Vec<u64> = self
                .blocks
                .iter()
                .filter(|(_, c)| c.batch_id == bid && c.page_frame == frame)
                .map(|(&phys, _)| phys)
                .collect();
            for phys in &dead_members {
                self.remove_block(*phys);
            }
            if let Some(batch) = self.batches.get_mut(&bid) {
                batch
                    .members
                    .retain(|phys| !dead_members.iter().any(|dead| dead == phys));
            }
        }
    }

    fn compiled_count(&self) -> usize {
        self.blocks.len()
    }

    fn executed_blocks(&self) -> u64 {
        self.executed_blocks
    }

    fn retired_via_jit(&self) -> u64 {
        self.retired_via_jit
    }

    fn translation_coverage(&self) -> TranslationCoverage {
        self.coverage.snapshot()
    }

    fn note_jit_retired(&mut self, retired: u64) {
        self.retired_via_jit = self.retired_via_jit.wrapping_add(retired);
    }

    // ── E4-T18: chaining ──

    fn set_chaining(&mut self, on: bool) {
        self.chaining = on;
    }

    fn chaining(&self) -> bool {
        self.chaining
    }

    fn set_chain_depth_budget(&mut self, n: u32) {
        self.chain_depth_budget = n.max(1);
    }

    fn chain_depth_budget(&self) -> u32 {
        self.chain_depth_budget
    }

    /// One block per call: the native executor never chains inside a module, so it ignores the
    /// direct-chain fuel and the core need not compute it per host entry.
    fn uses_direct_chain_fuel(&self) -> bool {
        false
    }

    fn link_edge(&mut self, from_phys: u64, edge: u8, to_phys: u64) {
        if !self.chaining {
            return;
        }
        // Both endpoints must be live-compiled; the successor's table index is what the slot holds.
        let Some(&ti) = self.phys_to_index.get(&to_phys) else {
            return;
        };
        let (slot_base, nslots) = match self.blocks.get(&from_phys) {
            Some(c) => (c.slot_base, c.nslots),
            None => return,
        };
        if edge >= nslots {
            // Out-of-range edge (a dynamic `jalr` target) — never statically linked.
            return;
        }
        let slot = slot_base + u32::from(edge);
        let cur = self.slots[slot as usize];
        if cur == ti {
            return; // already linked to this successor — count the edge only once.
        }
        if cur != STUB {
            // Re-target: drop the stale incoming record (shouldn't happen for a static edge, but
            // keep the map exact).
            if let Some(v) = self.incoming.get_mut(&cur) {
                v.retain(|x| *x != slot);
            }
        }
        self.slots[slot as usize] = ti;
        self.incoming.entry(ti).or_default().push(slot);
        self.stats.links_made += 1;
    }

    fn linked_target(&self, from_phys: u64, edge: u8) -> Option<u64> {
        let c = self.blocks.get(&from_phys)?;
        if edge >= c.nslots {
            return None;
        }
        let slot = self.slots[(c.slot_base + u32::from(edge)) as usize];
        if slot == STUB {
            return None;
        }
        self.table[slot as usize]
    }

    fn note_chain(&mut self, depth: u32) {
        self.stats.dispatch_entries += 1;
        if depth > self.stats.max_chain_depth {
            self.stats.max_chain_depth = depth;
        }
        let bucket = (depth as usize).min(CHAIN_DEPTH_HIST_LEN - 1);
        self.stats.depth_hist[bucket] += 1;
    }

    fn chain_stats(&self) -> ChainStats {
        self.stats
    }

    // ── E4-T20: budgets, eviction policy, stats ──

    fn set_jit_budget(&mut self, budget: JitCacheBudget) {
        self.budget = budget;
        // A shrunk budget applies immediately: evict down to fit (no incoming batch this call).
        self.enforce_budget(0, 0);
    }

    fn jit_budget(&self) -> JitCacheBudget {
        self.budget
    }

    fn set_evict_policy(&mut self, policy: EvictPolicy) {
        self.policy = policy;
    }

    fn evict_policy(&self) -> EvictPolicy {
        self.policy
    }

    fn jit_cache_stats(&self) -> JitCacheStats {
        JitCacheStats {
            code_bytes: self.estimated_bytes(),
            batches: self.batches.len(),
            table_slots: self.table.len(),
            metadata_bytes: self.metadata_bytes_est(),
            budget: self.budget,
            policy: self.policy,
            evictions: self.evictions,
            flushes: self.flushes,
            retranslations: self.retranslations,
            installs: self.installs,
            generation: self.generation,
        }
    }

    fn take_evicted(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.newly_evicted)
    }

    fn evict_batch_containing(&mut self, phys_pc: u64) -> bool {
        let Some(bid) = self.blocks.get(&phys_pc).map(|c| c.batch_id) else {
            return false;
        };
        self.evict_batch(bid)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Batch, Compiled, HostCtx, INSTANCE_OVERHEAD_BYTES, JitBuildHasher, JitKeyHasher, JitMap,
        WasmtimeExecutor,
    };
    use std::hash::{BuildHasher, Hash, Hasher};
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use wasm_emit::{ExportKind, FuncBuilder, FuncType, Limits, MemType, ModuleBuilder, ValType};
    use wasm_vm_core::bus::mmap::DRAM_BASE;
    use wasm_vm_core::decode::Instr;
    use wasm_vm_core::dispatch::{DecodedBlock, MicroOp};
    use wasm_vm_core::hart::Hart;
    use wasm_vm_core::jit::{CompiledBlockExecutor, ExitCode, abi};
    use wasm_vm_core::mmio::{RecordingDevice, SystemBus, Width};
    use wasm_vm_core::ram::Ram;
    use wasmtime::{Module, Store};

    static EQUALITY_PROBES: AtomicUsize = AtomicUsize::new(0);

    #[derive(Clone, Copy)]
    struct ProbeKey(u64);

    impl Hash for ProbeKey {
        fn hash<H: Hasher>(&self, state: &mut H) {
            state.write_u64(self.0);
        }
    }

    impl PartialEq for ProbeKey {
        fn eq(&self, other: &Self) -> bool {
            EQUALITY_PROBES.fetch_add(1, Ordering::Relaxed);
            self.0 == other.0
        }
    }

    impl Eq for ProbeKey {}

    fn undo_xor_right(mut value: u64, shift: u32) -> u64 {
        let mut distance = shift;
        while distance < 64 {
            value ^= value >> distance;
            distance *= 2;
        }
        value
    }

    fn inverse_odd(value: u64) -> u64 {
        let mut inverse = value;
        for _ in 0..6 {
            inverse = inverse.wrapping_mul(2u64.wrapping_sub(value.wrapping_mul(inverse)));
        }
        inverse
    }

    fn unmix_jit_hash(mut hash: u64) -> u64 {
        hash = undo_xor_right(hash, 31);
        hash = hash.wrapping_mul(inverse_odd(0x94d0_49bb_1331_11eb));
        hash = undo_xor_right(hash, 27);
        hash = hash.wrapping_mul(inverse_odd(0xbf58_476d_1ce4_e5b9));
        undo_xor_right(hash, 30)
    }

    #[test]
    fn mixed_jit_maps_survive_aligned_same_low_bit_churn() {
        const N: usize = 32 * 1024;

        // Every physical-PC key has the same low 32 bits (and is page aligned), an adversarial
        // pattern for raw-identity hashers. Insert, retrieve in reverse order, then remove a sparse
        // subset and prove all surviving identities remain exact.
        let mut pc_map = JitMap::<u64, u64>::default();
        pc_map.reserve(N);
        for i in 0..N as u64 {
            let key = (i << 32) | 0x1000;
            assert_eq!(pc_map.insert(key, i ^ 0x5a5a_5a5a), None);
        }
        for i in (0..N as u64).rev() {
            let key = (i << 32) | 0x1000;
            assert_eq!(pc_map.get(&key), Some(&(i ^ 0x5a5a_5a5a)));
        }
        for i in (0..N as u64).step_by(3) {
            let key = (i << 32) | 0x1000;
            assert_eq!(pc_map.remove(&key), Some(i ^ 0x5a5a_5a5a));
        }
        for i in 0..N as u64 {
            let key = (i << 32) | 0x1000;
            assert_eq!(pc_map.contains_key(&key), i % 3 != 0);
        }

        // Compact batch/table ids use the u32 hasher entry point. Hold their low 12 bits constant
        // too, so both integer-width implementations are exercised by the churn gate.
        let mut id_map = JitMap::<u32, u32>::default();
        id_map.reserve(N);
        for i in 0..N as u32 {
            let key = (i << 12) | 0x80;
            assert_eq!(id_map.insert(key, i.rotate_left(7)), None);
        }
        for i in (0..N as u32).rev() {
            let key = (i << 12) | 0x80;
            assert_eq!(id_map.remove(&key), Some(i.rotate_left(7)));
        }
        assert!(id_map.is_empty());
    }

    #[test]
    fn deterministic_jit_hasher_resists_chosen_probe_clusters() {
        const N: usize = 1_024;
        const BUCKET_BITS: u32 = 15;
        const LOW_BUCKET: u64 = 0x1234;
        const CONTROL_TAG: u64 = 0x55;

        // The seedless SplitMix finalizer is a public permutation. Choose output hashes with the
        // same HashMap bucket bits and SwissTable h2 tag, invert them, and retain instruction-aligned
        // input keys. A caller controlling the physical-key space can build the whole cluster
        // without observing any executor-local secret.
        let mut keys = Vec::with_capacity(N + 1);
        for middle in 0u64.. {
            let hash = (CONTROL_TAG << 57) | (middle << BUCKET_BITS) | LOW_BUCKET;
            let key = unmix_jit_hash(hash);
            if key & 3 != 0 {
                continue;
            }
            assert_eq!(JitKeyHasher::mix(key), hash);
            keys.push(ProbeKey(key));
            if keys.len() == N + 1 {
                break;
            }
        }

        let mut map = JitMap::<ProbeKey, u64>::default();
        map.reserve(N);
        for (index, key) in keys[..N].iter().copied().enumerate() {
            assert_eq!(map.insert(key, index as u64), None);
        }
        EQUALITY_PROBES.store(0, Ordering::Relaxed);
        assert_eq!(map.get(&keys[N]), None);
        let probes = EQUALITY_PROBES.load(Ordering::Relaxed);
        assert!(
            probes < 64,
            "guest-chosen aligned PCs formed a {probes}-entry probe cluster in a {N}-entry JIT map"
        );
    }

    #[test]
    fn mapped_dram_pcs_do_not_form_chosen_probe_clusters() {
        const N: usize = 128;
        const BASE: u64 = 0x8000_0000;
        const SPAN: u64 = 128 * 1024 * 1024;
        const BUCKET_MASK: u64 = 0xff;

        // Even without inverting the mixer or leaving the default 128 MiB DRAM window, a guest can
        // scan aligned code addresses and select PCs with one ideal bucket and one h2 control tag.
        let reference = JitKeyHasher::mix(BASE);
        let wanted_bucket = reference & BUCKET_MASK;
        let wanted_tag = reference >> 57;
        let mut keys = Vec::with_capacity(N + 1);
        for key in (BASE..BASE + SPAN).step_by(4) {
            let hash = JitKeyHasher::mix(key);
            if hash & BUCKET_MASK == wanted_bucket && hash >> 57 == wanted_tag {
                keys.push(ProbeKey(key));
                if keys.len() == N + 1 {
                    break;
                }
            }
        }
        assert_eq!(keys.len(), N + 1, "attack must stay inside mapped DRAM");

        let mut map = JitMap::<ProbeKey, u64>::default();
        map.reserve(N);
        for (index, key) in keys[..N].iter().copied().enumerate() {
            assert_eq!(map.insert(key, index as u64), None);
        }
        EQUALITY_PROBES.store(0, Ordering::Relaxed);
        assert_eq!(map.get(&keys[N]), None);
        let probes = EQUALITY_PROBES.load(Ordering::Relaxed);
        assert!(
            probes < 32,
            "mapped guest PCs formed a {probes}-entry probe cluster in a {N}-entry JIT map"
        );
    }

    #[test]
    fn keyed_hasher_accumulates_repeated_writes_without_resetting_the_secret() {
        let builder = JitBuildHasher::default();

        let finish = |words: &[u64]| {
            let mut hasher = builder.build_hasher();
            for &word in words {
                hasher.write_u64(word);
            }
            hasher.finish()
        };

        let first_only = finish(&[0x1111]);
        let second_only = finish(&[0x2222]);
        let first_then_second = finish(&[0x1111, 0x2222]);
        let second_then_first = finish(&[0x2222, 0x1111]);

        assert_ne!(
            first_then_second, second_only,
            "the second write reset keyed state"
        );
        assert_ne!(
            first_then_second, first_only,
            "the second write was ignored"
        );
        assert_ne!(
            first_then_second, second_then_first,
            "write order was discarded"
        );

        let mut generic = builder.build_hasher();
        generic.write(b"first");
        generic.write(b"second");
        let combined_generic = generic.finish();
        let mut suffix_only = builder.build_hasher();
        suffix_only.write(b"second");
        assert_ne!(
            combined_generic,
            suffix_only.finish(),
            "generic Hasher::write reset the prior keyed state"
        );
    }

    #[test]
    fn independent_executors_do_not_reuse_a_public_fixed_hash_permutation() {
        let mut outputs = std::collections::HashSet::new();
        for _ in 0..8 {
            let executor = WasmtimeExecutor::new();
            let mut hasher = executor.blocks.hasher().build_hasher();
            hasher.write_u64(0x8000_1000);
            outputs.insert(hasher.finish());
        }
        assert!(
            outputs.len() > 1,
            "independent JIT registries reused one fixed public hash permutation"
        );
    }

    fn unexpected_store_trap_module(mmio: u64, value: u64, dirty_x5: u64) -> Vec<u8> {
        let mut module = ModuleBuilder::new();
        let store_type = module.add_type(FuncType::new(
            &[ValType::I64, ValType::I64, ValType::I32],
            &[],
        ));
        let store = module.import_func("env", "store", store_type);
        let run_type = module.add_type(FuncType::new(&[ValType::I32], &[ValType::I32]));
        let run = module.add_function(run_type);
        let memory = module.add_memory(MemType {
            limits: Limits::bounded(1, 1),
        });
        module.export("mem", ExportKind::Memory, memory);
        module.export("run", ExportKind::Func, run);

        let mut body = FuncBuilder::new(&[ValType::I32]);
        // Dirty the module image first. An unexpected trap must not commit this value to Hart.
        body.local_get(0);
        body.i32_const((abi::XREG_BASE + 5 * 8) as i32);
        body.i32_add();
        body.i64_const(dirty_x5 as i64);
        body.i64_store(3, 0);
        // Commit one observable imported side effect, then trap without recording a guest fault.
        body.i64_const(mmio as i64);
        body.i64_const(value as i64);
        body.i32_const(8);
        body.call(store);
        body.unreachable();
        module.add_code(body.finish());
        module.finish()
    }

    fn inject_test_module(executor: &mut WasmtimeExecutor, phys: u64, bytes: &[u8]) {
        let module = Module::new(&executor.engine, bytes).expect("compile malicious test module");
        let mut store = Store::new(&executor.engine, HostCtx::EMPTY);
        let instance = executor
            .linker
            .instantiate(&mut store, &module)
            .expect("instantiate malicious test module");
        let mem = instance
            .get_memory(&mut store, "mem")
            .expect("test module memory");
        let run = instance
            .get_typed_func::<i32, i32>(&mut store, "run")
            .expect("test module run");
        let batch_id = executor.next_batch_id;
        executor.next_batch_id = executor.next_batch_id.wrapping_add(1);
        let (table_index, slot_base) = executor.alloc_block(phys, 1);
        executor.blocks.insert(
            phys,
            Compiled {
                run,
                mem,
                page_frame: phys >> 12,
                table_index,
                slot_base,
                nslots: 1,
                batch_id,
                uses_fp: true,
            },
        );
        executor.batches.insert(
            batch_id,
            Batch {
                members: vec![phys],
                est_bytes: bytes.len() as u64 + INSTANCE_OVERHEAD_BYTES,
                last_tick: executor.clock,
                store,
                fp_image: None,
            },
        );
    }

    fn assert_batch_host_contexts_clear(executor: &WasmtimeExecutor) {
        for batch in executor.batches.values() {
            assert!(batch.store.data().hart.is_null());
            assert!(batch.store.data().bus.is_null());
            assert_eq!(batch.store.data().trap, None);
        }
    }

    #[test]
    fn unexpected_engine_trap_after_mmio_fails_closed_without_register_commit() {
        const BAD_PHYS: u64 = DRAM_BASE;
        const CLEAN_PHYS: u64 = DRAM_BASE + 0x1000;
        const VIRTUAL_PC: u64 = 0x4000_1000;
        const MMIO: u64 = 0x1000_0000;
        const VALUE: u64 = 0x1122_3344_5566_7788;
        const X5_INITIAL: u64 = 0xaaaa_bbbb_cccc_dddd;
        const X5_MODULE_DIRTY: u64 = 0xdead_beef_cafe_f00d;

        let mut executor = WasmtimeExecutor::new();
        let malicious = unexpected_store_trap_module(MMIO, VALUE, X5_MODULE_DIRTY);
        inject_test_module(&mut executor, BAD_PHYS, &malicious);

        let mut hart = Hart::default();
        hart.regs.pc = VIRTUAL_PC;
        hart.regs.write(5, X5_INITIAL);
        let mut bus = SystemBus::new(Ram::new(64 * 1024).expect("test RAM"));
        let (device, log) = RecordingDevice::new(0);
        bus.attach(MMIO, 0x100, Box::new(device))
            .expect("attach recording MMIO");

        let failure = catch_unwind(AssertUnwindSafe(|| {
            executor.execute(BAD_PHYS, &mut hart, &mut bus)
        }));
        assert!(
            failure.is_err(),
            "an unclassified post-dispatch engine trap must fail closed"
        );
        assert_eq!(
            log.borrow().writes.as_slice(),
            &[(0, Width::B8, VALUE)],
            "the already-committed MMIO write must occur exactly once"
        );
        assert_eq!(hart.regs.read(5), X5_INITIAL, "module x5 was committed");
        assert_eq!(hart.regs.pc, VIRTUAL_PC, "module PC was committed");
        assert_eq!(executor.executed_blocks, 0);
        assert_batch_host_contexts_clear(&executor);

        // Catching the deliberate test panic must not leave HostCtx poisoned: a separate ordinary
        // translated block can still dispatch through the same Store and executor.
        let clean = DecodedBlock::new(
            CLEAN_PHYS,
            vec![MicroOp {
                instr: Instr::Addi {
                    rd: 5,
                    rs1: 5,
                    imm: 1,
                },
                len: 4,
                raw: 0,
            }],
            4,
        );
        executor.install(&clean);
        hart.regs.pc = CLEAN_PHYS;
        let exit = executor
            .execute(CLEAN_PHYS, &mut hart, &mut bus)
            .expect("clean dispatch after caught test panic");
        assert_eq!(exit.code, ExitCode::Fallthrough);
        assert_eq!(hart.regs.read(5), X5_INITIAL.wrapping_add(1));
        assert_eq!(log.borrow().writes.len(), 1, "clean block replayed MMIO");
        assert_batch_host_contexts_clear(&executor);
    }
}
