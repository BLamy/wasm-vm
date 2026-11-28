//! # `jit-translate` — E4-T09: RV64I basic-block → WASM function translation
//!
//! The heart of the WASM JIT (`docs/jit-architecture.md` §3–§4). [`translate_block`] turns exactly
//! one predecoded [`DecodedBlock`] (RV64I only) into one WASM *module* exporting a single function
//! `run(state_base: i32) -> i32` (or the browser direct-chain form
//! `run(state_base: i32, root: i32, entry_pc: i64) -> i32`) that implements the frozen E4-T06 ABI:
//!
//! * **Register mapping — lazy load, eager writeback.** Guest x1..x31 live in WASM `i64` locals. A
//!   register is loaded from the `CpuState` region of linear memory (`state_base + 8*r`) on first
//!   read in the block and kept in its local thereafter; `x0` reads fold to `i64.const 0` and writes
//!   are discarded. Every register a block dirties is written back to linear memory at *every* exit
//!   point (the correct-and-simple discipline of §3.2 — writeback the whole dirty set before any
//!   exit / any op that could be observed by the runtime).
//! * **Exits.** The block writes `exit_pc` (next guest PC) + `exit_reason` into the header and
//!   returns an [`ExitCode`]: straight-line end / not-taken branch → [`ExitCode::Fallthrough`];
//!   taken branch / `jal` / `jalr` → [`ExitCode::BranchTaken`]; `ecall`/`ebreak` → [`ExitCode::Trap`].
//! * **Loads/stores** side-exit to two runtime imports (`env.load` / `env.store`) — the real inline
//!   TLB fast path is E4-T11. The imports carry the effective address + width, matching the
//!   interpreter's memory effects exactly.
//!
//! Semantics are taken verbatim from `wasm-vm-core`'s `Hart::execute` (the reference), not guessed:
//! `*W` ops compute in i32 then sign-extend, RV64 shifts mask to 6 bits (5 for `*W`), `jalr` clears
//! bit 0, `slt`/`sltu` are signed/unsigned. The differential harness (`tests/differential.rs`) proves
//! byte-identity under wasmtime against `Hart::exec_oracle`.
//!
//! Scope is **RV64I base integer + the M (multiply/divide) extension** (E4-T13 added M with exact
//! RISC-V corner-case semantics — the div/rem trap guards + the composed MULH* high-multiply). C
//! (compressed) ops arrive pre-expanded to their 32-bit form from the E4-T05 predecoder, each with a
//! per-op 2-byte length, so all PC arithmetic (fall-through, branch/jal targets, `pc+2` link values,
//! block byte-ranges) is length-driven and correct for mixed-width blocks. A/F/D and CSR/system
//! instructions remain out of scope (later tickets); [`translate_block`] returns
//! [`TranslateError::Unsupported`] for them so the caller keeps interpreting the block.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec::Vec;
use wasm_emit::{
    BlockType, ExportKind, FuncBuilder, FuncType, GlobalType, Limits, MemType, ModuleBuilder,
    Mutability, RefType, TableType, ValType,
};
use wasm_vm_core::decode::{FpArithOp, FpFusedOp, FpIntWidth, Instr};
use wasm_vm_core::dispatch::{DecodedBlock, MicroOp, is_terminator};

mod fp_ext;
#[cfg(not(feature = "zicsr-stub"))]
pub mod page_unit;

// ── E4-T25 test-only mutation hooks ─────────────────────────────────────────
//
// The verification doctrine (E4-T25) must PROVE its lockstep/fuzz rig can actually catch a
// mis-translation, not just hope so. To do that without ever shipping a broken translator, this
// crate carries a set of DELIBERATE mis-translations behind the `mutation-testing` cargo feature
// (OFF by default → the entire mechanism compiles to `false` and is optimized away, so the shipped
// translator is byte-for-byte unchanged). When the feature is on, a test sets the active mutation
// via the `mutation` module and every generated block for the process emits the buggy form at the
// hooked codegen site, so the fuzzer/lockstep comparator observes a JIT-vs-interpreter divergence.
//
// The registry is a single process-global atomic (works in `no_std` via `core::sync::atomic`; the
// tests drive it single-threaded). Each hook is a `#[inline]` predicate that is a literal `false`
// when the feature is off, so no shipping code path branches on it.
#[allow(dead_code)] // NONE + ACTIVE are only read under the `mutation-testing` feature.
pub(crate) mod mut_hooks {
    use core::sync::atomic::AtomicU8;
    /// No mutation — the correct translator.
    pub const NONE: u8 = 0;
    /// SRAW emitted as a 64-bit arithmetic shift (wrong operand width + shift mask: 6-bit mod-64 on
    /// the full 64-bit `rs1` instead of a 5-bit mod-32 on `(i32)rs1`). The ticket's named
    /// "off-by-one shift mask" / "mis-translate SRAW" bug.
    pub const SHIFT_MASK_WRONG: u8 = 1;
    /// LW lowered with the LWU (zero-extending) load kind — the dropped sign-extension bug.
    pub const LW_DROP_SEXT: u8 = 2;
    /// A conditional branch's TAKEN exit skips the dirty-register writeback — the "wrong writeback on
    /// a taken-branch exit" bug (a register dirtied before the branch is not flushed to memory).
    pub const TAKEN_BRANCH_NO_WRITEBACK: u8 = 3;
    /// DIV/REM drop the architectural divide-by-zero override `select`, so `x/0` yields the sanitized
    /// `x/1 == x` instead of the RISC-V-defined `-1` (div) / dividend (rem). A semantic-mine bug.
    pub const DIV_ZERO_WRONG: u8 = 4;
    /// JALR omits the mandatory `target & !1` bit-0 clear — diverges only on odd computed targets.
    pub const JALR_NO_CLEAR_BIT0: u8 = 5;
    pub(crate) static ACTIVE: AtomicU8 = AtomicU8::new(NONE);
}

/// E4-T25: the process-global mutation registry (test-only, `mutation-testing` feature). Setting a
/// non-`NONE` mutation makes every subsequently-translated block emit that deliberate bug.
#[cfg(feature = "mutation-testing")]
pub mod mutation {
    use super::mut_hooks;
    pub use super::mut_hooks::{
        DIV_ZERO_WRONG, JALR_NO_CLEAR_BIT0, LW_DROP_SEXT, NONE, SHIFT_MASK_WRONG,
        TAKEN_BRANCH_NO_WRITEBACK,
    };
    use core::sync::atomic::Ordering;
    /// Human-readable name for a mutation code (for repro reports).
    pub fn name(m: u8) -> &'static str {
        match m {
            NONE => "none",
            SHIFT_MASK_WRONG => "sraw-wrong-shift-mask",
            LW_DROP_SEXT => "lw-dropped-sign-extension",
            TAKEN_BRANCH_NO_WRITEBACK => "taken-branch-skips-writeback",
            DIV_ZERO_WRONG => "div-by-zero-wrong-result",
            JALR_NO_CLEAR_BIT0 => "jalr-omits-bit0-clear",
            _ => "unknown",
        }
    }
    /// The full set of injected bugs the adversarial mutation-adequacy sweep runs over.
    pub const ALL: [u8; 5] = [
        SHIFT_MASK_WRONG,
        LW_DROP_SEXT,
        TAKEN_BRANCH_NO_WRITEBACK,
        DIV_ZERO_WRONG,
        JALR_NO_CLEAR_BIT0,
    ];
    /// Activate mutation `m` for all subsequent translations in this process.
    pub fn set(m: u8) {
        mut_hooks::ACTIVE.store(m, Ordering::SeqCst);
    }
    /// Restore the correct translator.
    pub fn clear() {
        set(NONE);
    }
    /// The currently-active mutation.
    pub fn active() -> u8 {
        mut_hooks::ACTIVE.load(Ordering::SeqCst)
    }
}

#[inline(always)]
fn mutation_is(_m: u8) -> bool {
    #[cfg(feature = "mutation-testing")]
    {
        mut_hooks::ACTIVE.load(core::sync::atomic::Ordering::SeqCst) == _m
    }
    #[cfg(not(feature = "mutation-testing"))]
    {
        false
    }
}

/// The frozen `CpuState` linear-memory layout (subset E4-T09 touches), byte offsets from the
/// `state_base` argument (`docs/jit-architecture.md` §3.1). Kept as a struct — not scattered
/// literals — so the one authoritative definition is here and the harness reads back through the
/// *same* offsets a mutation would have to change in lock-step (adversarial #3 pins the literals
/// independently in the test).
#[derive(Clone, Copy, Debug)]
pub struct Abi {
    /// Base of the `x[0..32]` guest integer register array (each register is 8 bytes).
    pub xreg_base: u32,
    /// Raw FLEN=64 register image and packed FP control/dirty metadata.
    pub freg_base: u32,
    pub fp_state: u32,
    /// `exit_reason` — the [`ExitCode`] the block wrote before returning.
    pub exit_reason: u32,
    /// `exit_pc` — the guest PC to resume at.
    pub exit_pc: u32,
    /// `exit_info` — aux payload (trap cause for `ecall`/`ebreak`).
    pub exit_info: u32,
    /// E4-T16: `entry_pc` — the guest VIRTUAL PC the block was entered at, written by the runtime
    /// before each `run` call. The block emits every guest-visible PC relative to this (see
    /// `push_pc_rel`) so compiled code is correct under paging and when reused from a new VA.
    pub entry_pc: u32,
    /// E4-T19: `chain_enabled` — a one-byte flag in the CpuState header the runtime writes before a
    /// `run` call. When ZERO (the deterministic native default), an intra-batch statically-known edge
    /// takes the plain "write exit protocol + return" path — byte-for-byte the E4-T18 per-block
    /// behavior, so the retire clock / interrupt batching stay exactly as proven. When NON-zero (the
    /// browser in-wasm chaining path, deferred to E4-T25's differential harness) the same edge instead
    /// makes a DIRECT `call` to the successor block's function in the SAME module (no `call_indirect`,
    /// no dispatch bounce), tail-returning its exit code. The direct call is emitted unconditionally
    /// into the bytes (AC3), gated at runtime by this flag.
    pub chain_enabled: u32,
    /// E4-T34: shared accumulator for the exact number of guest instructions retired by a direct
    /// in-module chain.
    pub chain_retired: u32,
    /// E4-T34: shared guest-work fuel consumed at each compiled-function entry. A successor that
    /// cannot fit returns [`ExitCode::Budget`] without executing an instruction.
    pub chain_budget: u32,
    /// E4-T34: remaining compiled-function entries allowed in the current in-module chain.
    pub chain_depth: u32,
    /// E4-T34: byte-sized side-effect barrier set by host imports that require a Rust boundary
    /// before another compiled successor can run.
    pub chain_abort: u32,
    /// E4-T34: generated direct-chain register write mask, stored beside the abort byte so the
    /// host can commit only registers that the executed chain may have changed.
    pub chain_reg_dirty: u32,
    /// E4-T34: count of raw inline-RAM stores waiting for host-side commit.
    pub store_log_count: u32,
    /// E4-T34: base of the raw inline-RAM store log in the shared state image.
    pub store_log_base: u32,
    /// E4-T34: capacity of the raw inline-RAM store log. Zero keeps the standalone inline-TLB
    /// translator in its historical raw-store mode without claiming host-side commit semantics.
    pub store_log_capacity: u32,
    /// Whether this ABI emits the bounded chain-fuel and retirement protocol. The frozen native
    /// ABI keeps it false; the browser imported-memory ABI opts in explicitly.
    pub direct_chain: bool,
    /// E4-T34/E4-T37: base of the browser's bounded virtual-target PIC. Each entry contains the
    /// target virtual PC and a one-based imported funcref-table index. Zero means no guarded dynamic
    /// successor is currently published.
    pub dynamic_map_base: u32,
    /// E4-T34: `dynamic_map_base` set mask; the map has power-of-two sets and 16-byte entries.
    pub dynamic_map_mask: u32,
    /// E4-T37: number of ways in each bounded dynamic-return PIC set. One preserves the original
    /// monomorphic layout; production uses four.
    pub dynamic_map_ways: u32,
    /// E4-T37: byte base of the per-entry expected host-page authority words. Zero disables the
    /// generated EXEC-TLB authority check for standalone translator harnesses.
    pub dynamic_authority_base: u32,
    /// E4-T37: shared counters incremented by generated dynamic-return probes.
    pub dynamic_attempts: u32,
    pub dynamic_hits: u32,
    pub dynamic_refusals: u32,
    /// E4-T39: shared entry-path counters incremented by generated table calls and authority
    /// predicates. Zero keeps the standalone/native ABI free of diagnostic stores.
    pub dynamic_enabled: u32,
    pub indirect_dispatches: u32,
    pub authority_checks: u32,
    /// E4-T34: whether translated `jalr` exits may use the guarded dynamic table path.
    pub dynamic_chain: bool,
    /// E4-T34: imported funcref table index used by guarded dynamic calls.
    pub chain_table: u32,
    /// E4-T35: byte base of the browser's per-block static-edge link slots. A block's reserved
    /// slot index is supplied to [`translate_batch_with_static_slots`]; each block owns two
    /// little-endian `u32` table entries at `static_map_base + slot * 8`. Zero disables the
    /// edge-local path and preserves the E4-T34 virtual-target fallback.
    pub static_map_base: u32,
    /// E4-T36: byte base of the two per-edge physical-authority words paired with
    /// `static_map_base`. A nonzero word is the host-linear page frame observed when the target
    /// was resolved; cross-page static exits validate the generated EXEC-TLB entry against it.
    /// Zero disables the authority predicate, preserving the standalone E4-T35 translator ABI.
    pub static_authority_base: u32,
    /// E4-T35: whether statically-known cross-module edges may use the edge-local slot table.
    pub static_chain: bool,
    /// E4-T34: base of the browser's one-byte-per-RAM-page compiled-code hazard bitmap. A raw
    /// inline-RAM store only aborts a chain when the physical page currently contains compiled
    /// code; zero disables the browser-only store-chain refinement.
    pub code_pages_base: u32,
    /// How generated loads/stores reach guest memory (E4-T11).
    pub mem: MemModel,
    /// E4-T11 inline-TLB layout (only consulted when `mem == InlineTlb`). Byte offsets into the ONE
    /// shared linear memory; the runtime lays the memory out at exactly these offsets.
    pub tlb: TlbLayout,
}

/// How translated loads/stores reach guest memory (`docs/jit-architecture.md` §4.2 / E4-T11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemModel {
    /// E4-T09 default: every load/store side-exits to the `env.load` / `env.store` imports; the
    /// runtime performs the whole translated + PMP-checked access. Simple and always correct; one
    /// host call-out per access.
    SoftmmuImports,
    /// E4-T11: the block inlines a direct-mapped software-TLB probe against arrays in the shared
    /// linear memory. On a hit (page cached with the right permission, naturally aligned) it does a
    /// raw `i64.load`/`store` straight into the guest-RAM window — no host call. On a miss (cold /
    /// tag mismatch / misaligned-or-straddling) it calls `env.softmmu_load` / `env.softmmu_store`,
    /// which runs the interpreter's exact `cload*`/`cstore*` path, fills the TLB, and returns.
    InlineTlb,
    /// Browser integration variant: loads use the inline-TLB probe, while stores always call the
    /// ordinary `env.store` import so the bus records SMC/DMA page writes and the hart applies
    /// LR/SC reservation invalidation. A runtime may promote stores to [`Self::InlineTlb`] only
    /// after providing an equivalent post-store commit log.
    InlineTlbLoads,
}

/// Fixed byte layout of the inline-TLB arrays + guest-RAM window inside the shared linear memory
/// (E4-T11). Three direct-mapped arrays (read / write / execute) of `entries` slots, each slot
/// `{ tag: i64, addend: i64 }` (16 bytes). `tag == (vpage) | VALID` selects the page (VALID is
/// bit 0, free because a 4 KiB page base has zero low bits); `addend` is chosen so the hit-path host
/// linear address is exactly `vaddr + addend`. Separate read/write arrays are what make a store to a
/// read-only page always miss (its write slot is never filled) — the permission distinction the
/// interpreter enforces, encoded structurally.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TlbLayout {
    /// Number of slots per array (power of two; index = `vpn & (entries-1)`).
    pub entries: u32,
    /// Byte base of the LOAD (read-permission) TLB array.
    pub read_base: u32,
    /// Byte base of the STORE (write-permission) TLB array.
    pub write_base: u32,
    /// Byte base of the FETCH (execute-permission) TLB array — reserved; fetch is not JITted.
    pub exec_base: u32,
    /// Byte offset in the linear memory where guest physical `dram_base` maps (page-aligned).
    pub ram_base: u32,
    /// The guest physical address that maps to `ram_base` (normally `DRAM_BASE`).
    pub dram_base: u64,
}

impl TlbLayout {
    /// Bytes per slot (`{tag,addend}` = 2×8).
    pub const SLOT: u32 = 16;
    /// Slot field: the `tag` i64.
    pub const TAG_OFF: u32 = 0;
    /// Slot field: the `addend` i64.
    pub const ADDEND_OFF: u32 = 8;
    /// The tag's VALID bit (bit 0; a page base's low 12 bits are always zero, so bit 0 is free).
    pub const VALID: i64 = 1;

    /// The frozen E4-T11 layout: 256 slots/array, arrays at 0x1000/0x2000/0x3000, guest RAM at
    /// 0x4000. `dram_base` is the canonical `DRAM_BASE` (0x8000_0000). Total linear-memory size the
    /// runtime must allocate is `ram_base + ram_bytes`.
    pub const FROZEN: TlbLayout = TlbLayout {
        entries: 256,
        read_base: 0x1000,
        write_base: 0x2000,
        exec_base: 0x3000,
        ram_base: 0x4000,
        dram_base: 0x8000_0000,
    };
}

impl Abi {
    /// The frozen layout from §3.1: `x[]` at `+0x000`, `exit_reason` `+0x218`, `exit_pc` `+0x220`,
    /// `exit_info` `+0x228`. Memory model defaults to the E4-T09 softmmu imports (the E4-T10
    /// executor and the E4-T09 differential harness use this).
    pub const FROZEN: Abi = Abi {
        xreg_base: 0x000,
        freg_base: 0x108,
        fp_state: 0x208,
        exit_reason: 0x218,
        exit_pc: 0x220,
        exit_info: 0x228,
        entry_pc: 0x230,
        chain_enabled: 0x250,
        chain_retired: 0x238,
        chain_budget: 0x240,
        chain_depth: 0x260,
        chain_abort: 0x248,
        chain_reg_dirty: 0x24c,
        store_log_count: 0,
        store_log_base: 0,
        store_log_capacity: 0,
        direct_chain: false,
        dynamic_map_base: 0,
        dynamic_map_mask: 0,
        dynamic_map_ways: 0,
        dynamic_authority_base: 0,
        dynamic_attempts: 0,
        dynamic_hits: 0,
        dynamic_refusals: 0,
        dynamic_enabled: 0,
        indirect_dispatches: 0,
        authority_checks: 0,
        dynamic_chain: false,
        chain_table: 0,
        static_map_base: 0,
        static_authority_base: 0,
        static_chain: false,
        code_pages_base: 0,
        mem: MemModel::SoftmmuImports,
        tlb: TlbLayout::FROZEN,
    };

    /// The frozen layout with the E4-T11 inline-TLB memory model selected.
    pub const INLINE_TLB: Abi = Abi {
        xreg_base: 0x000,
        freg_base: 0x108,
        fp_state: 0x208,
        exit_reason: 0x218,
        exit_pc: 0x220,
        exit_info: 0x228,
        entry_pc: 0x230,
        chain_enabled: 0x250,
        chain_retired: 0x238,
        chain_budget: 0x240,
        chain_depth: 0x260,
        chain_abort: 0x248,
        chain_reg_dirty: 0x24c,
        store_log_count: 0,
        store_log_base: 0,
        store_log_capacity: 0,
        direct_chain: false,
        dynamic_map_base: 0,
        dynamic_map_mask: 0,
        dynamic_map_ways: 0,
        dynamic_authority_base: 0,
        dynamic_attempts: 0,
        dynamic_hits: 0,
        dynamic_refusals: 0,
        dynamic_enabled: 0,
        indirect_dispatches: 0,
        authority_checks: 0,
        dynamic_chain: false,
        chain_table: 0,
        static_map_base: 0,
        static_authority_base: 0,
        static_chain: false,
        code_pages_base: 0,
        mem: MemModel::InlineTlb,
        tlb: TlbLayout::FROZEN,
    };
}

/// The frozen 9-variant exit-code enum (`docs/jit-architecture.md` §3.3). E4-T09 emits the first
/// three; the rest are reserved for later tickets (MMIO/MMU/CALL_INTERP/NOT_COMPILED/BUDGET).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ExitCode {
    Fallthrough = 0,
    BranchTaken = 1,
    Trap = 2,
    InterruptPoll = 3,
    Mmio = 4,
    MmuMiss = 5,
    CallInterp = 6,
    NotCompiled = 7,
    Budget = 8,
    /// Precise FS=Off trap; exit_info contains the original instruction bits.
    IllegalInstruction = 9,
}

/// Why a block could not be translated. The only case E4-T09 raises is an out-of-scope opcode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TranslateError {
    /// An instruction outside the translated ISA (RV64I + M): A/F/D, CSR, xRET, sfence, wfi. The
    /// caller keeps the block in the interpreter (T0/T1).
    Unsupported,
    /// Structural invariant violated (a terminator not at the block end). Should never happen for a
    /// well-formed `DecodedBlock`.
    Malformed,
}

// ── module layout constants ─────────────────────────────────────────────────
const STATE_BASE: u32 = 0; // param local 0 — the CpuState base address (i32)
const LOAD_IMPORT: u32 = 0; // env.load(addr i64, kind i32) -> i64
const STORE_IMPORT: u32 = 1; // env.store(addr i64, val i64, width i32)
// E4-T14 A-extension imports. AMO/LR/SC route through the runtime, which calls the interpreter's
// OWN atomic + reservation code (`Hart::jit_amo/jit_lr/jit_sc`) — byte-identical semantics AND a
// single shared `resv` state, so a JIT/interp tier switch mid-LR/SC is coherent. (The forward-
// looking inline wasm-atomic-RMW form the ticket also envisions needs guest RAM in the wasm linear
// memory, which the integrated executor does not have yet — E4-T11 deferred that — so it is not the
// integrated path; see the module docs.)
const AMO_IMPORT: u32 = 2; // env.amo(addr i64, val i64, op i32, width i32) -> i64 (old value)
const LR_IMPORT: u32 = 3; // env.lr(addr i64, width i32) -> i64 (rd value)
const SC_IMPORT: u32 = 4; // env.sc(addr i64, val i64, width i32) -> i64 (0 success / 1 fail)
const FP_ARITH_IMPORT: u32 = 5; // optional env.fp_arith_s(a i32, b i32, mul i32, rm i32) -> i64
const ALIGN8: u32 = 3; // log2(8) memarg alignment hint for i64 loads/stores

/// The `AmoOp` discriminant passed to the `env.amo` import — MUST match the mapping
/// `Hart::jit_amo` decodes (0 swap … 8 maxu).
fn amo_op_code(op: wasm_vm_core::decode::AmoOp) -> i32 {
    use wasm_vm_core::decode::AmoOp::*;
    match op {
        Swap => 0,
        Add => 1,
        Xor => 2,
        And => 3,
        Or => 4,
        Min => 5,
        Max => 6,
        Minu => 7,
        Maxu => 8,
    }
}

/// Load "kind" codes passed to the `env.load` import: width + signedness, matching the
/// interpreter's extension rules for `lb/lh/lw/ld/lbu/lhu/lwu`.
mod load_kind {
    pub const LB: i32 = 0;
    pub const LH: i32 = 1;
    pub const LW: i32 = 2;
    pub const LD: i32 = 3;
    pub const LBU: i32 = 4;
    pub const LHU: i32 = 5;
    pub const LWU: i32 = 6;
}

/// Per-register allocation state for one block translation.
#[derive(Clone, Copy)]
struct GlobalInfo {
    registers: [u32; 32],
    entry_mask: u32,
    writeback_mask: u32,
    chain_budget: u32,
    chain_depth: u32,
    chain_enabled: u32,
    dirty: u32,
}

struct Regs {
    /// Local index holding guest register `r`, once materialized (loaded or written).
    local: [Option<u32>; 32],
    /// Optional per-module register globals used by browser direct-chain batches. A direct call
    /// keeps these values live across generated functions; host/cross-module exits materialize
    /// them back into the frozen state image before returning.
    globals: Option<[u32; 32]>,
    /// The second function parameter in a global-register batch: nonzero means this is a host or
    /// cross-module entry and must load the globals from `state_base` first.
    root_local: Option<u32>,
    /// Registers a host/root entry must initialize from the shared state image. This is the union
    /// of source and destination registers in the batch so every value a later direct successor
    /// may read or write is valid without a 31-register prologue sweep.
    entry_mask: u32,
    /// Registers that may have been written by any block in the batch. Host/cross-module exits
    /// materialize exactly this static set; direct successors keep their globals live.
    writeback_mask: u32,
    /// Optional direct-chain protocol globals. Budget/depth/enabled stay live across same-module
    /// calls; `chain_abort` remains in shared memory because host imports set it asynchronously.
    chain_budget_global: Option<u32>,
    chain_depth_global: Option<u32>,
    chain_enabled_global: Option<u32>,
    dirty_global: Option<u32>,
    /// Whether guest register `r` was modified and must be written back at exits.
    dirty: [bool; 32],
    /// E4-T16: the block's entry PC the compile-time PC constants are relative to (`phys_start`).
    /// Every guest-visible PC the block writes (branch/jal targets, `auipc`, link values, `exit_pc`,
    /// fault mepc) is emitted as `entry_local + (abs - base_pc)` so it is the running guest's VIRTUAL
    /// PC, not the physical block key — the phys-keying invariant requires a block reused from a
    /// DIFFERENT virtual address to produce correct virtual PCs, so the entry VA is a RUNTIME input.
    base_pc: u64,
    /// The WASM local (i64) holding the runtime-supplied entry virtual PC (loaded from
    /// `abi.entry_pc` at the function prologue).
    entry_local: u32,
    /// E4-T34: the chain-retired value observed at this function's entry. Potentially trapping
    /// imports publish a precise prefix from this stable base; a clean exit publishes the full
    /// block span.
    chain_start: Option<u32>,
}

impl Regs {
    fn new(
        base_pc: u64,
        entry_local: u32,
        chain_start: Option<u32>,
        global_info: Option<GlobalInfo>,
        root_local: Option<u32>,
    ) -> Self {
        let (
            globals,
            entry_mask,
            writeback_mask,
            chain_budget_global,
            chain_depth_global,
            chain_enabled_global,
            dirty_global,
        ) = match global_info {
            Some(info) => (
                Some(info.registers),
                info.entry_mask,
                info.writeback_mask,
                Some(info.chain_budget),
                Some(info.chain_depth),
                Some(info.chain_enabled),
                Some(info.dirty),
            ),
            None => (None, 0, 0, None, None, None, None),
        };
        Regs {
            local: [None; 32],
            globals,
            root_local,
            entry_mask,
            writeback_mask,
            chain_budget_global,
            chain_depth_global,
            chain_enabled_global,
            dirty_global,
            dirty: [false; 32],
            base_pc,
            entry_local,
            chain_start,
        }
    }
}

/// E4-T16: push the guest VIRTUAL PC for compile-time-absolute `abs` onto the stack as an i64 —
/// `entry_local + (abs - base_pc)`. `abs` is a physical-keyed constant (`base_pc`-relative); the
/// delta is a fixed compile-time offset added to the runtime entry VA, so a block reused from a new
/// virtual mapping (the phys-keying reuse case) still writes correct virtual PCs.
fn push_pc_rel(f: &mut FuncBuilder, regs: &Regs, abs: u64) {
    f.local_get(regs.entry_local);
    let delta = abs.wrapping_sub(regs.base_pc) as i64;
    if delta != 0 {
        f.i64_const(delta);
        f.i64_add();
    }
}

/// Publish the exact retirement prefix for a potentially trapping operation. On a successful
/// operation the block's clean exit overwrites this with the full span; on an import exception the
/// runtime reads this value after the wasm stack unwinds.
fn record_chain_retired(f: &mut FuncBuilder, regs: &Regs, abi: &Abi, retired: u64) {
    let Some(chain_start) = regs.chain_start else {
        return;
    };
    f.local_get(STATE_BASE);
    f.local_get(chain_start);
    f.i64_const(retired as i64);
    f.i64_add();
    f.i64_store(ALIGN8, abi.chain_retired);
}

/// Increment one generated direct-chain telemetry counter. A zero offset keeps the frozen/native
/// ABI byte-compatible and omits the counter operation entirely.
fn emit_chain_counter_inc(f: &mut FuncBuilder, offset: u32) {
    if offset == 0 {
        return;
    }
    f.local_get(STATE_BASE);
    f.local_get(STATE_BASE);
    f.i64_load(ALIGN8, offset);
    f.i64_const(1);
    f.i64_add();
    f.i64_store(ALIGN8, offset);
}

/// Enter the E4-T34 direct-chain protocol. The first block is checked by the core before dispatch,
/// but direct successors must repeat this guard so a chained call never consumes more guest work
/// than the enclosing `Machine::run` budget.
fn emit_chain_prologue(f: &mut FuncBuilder, regs: &Regs, abi: &Abi, nops: u64) {
    emit_chain_budget_get(f, regs, abi);
    f.i64_const(nops as i64);
    f.i64_lt_u();
    emit_chain_depth_get(f, regs, abi);
    f.i64_eqz();
    f.i32_or();
    f.if_(BlockType::Empty);
    writeback(f, regs, abi);
    write_pc_local(f, abi, regs.entry_local);
    write_reason(f, abi, ExitCode::Budget);
    f.i32_const(ExitCode::Budget as i32);
    f.return_();
    f.else_();
    emit_chain_budget_get(f, regs, abi);
    f.i64_const(nops as i64);
    f.i64_sub();
    emit_chain_budget_set(f, regs, abi);
    emit_chain_depth_get(f, regs, abi);
    f.i64_const(1);
    f.i64_sub();
    emit_chain_depth_set(f, regs, abi);
    f.end();
}

/// Emit the chain debit only for a host/cross-module entry. A same-module direct caller has
/// already checked and debited this successor before the call, so repeating the prologue would
/// add work to every generated-function entry without adding a safety check.
fn emit_chain_prologue_for_entry(
    f: &mut FuncBuilder,
    regs: &Regs,
    abi: &Abi,
    nops: u64,
    root_local: Option<u32>,
) {
    let Some(root_local) = root_local else {
        emit_chain_prologue(f, regs, abi, nops);
        return;
    };
    f.local_get(root_local);
    f.i32_eqz();
    f.if_(BlockType::Empty);
    // root == 0: the direct caller owns this block's fuel/depth debit.
    f.else_();
    emit_chain_prologue(f, regs, abi, nops);
    f.end();
}

/// Stop a direct chain at a block whose first operation is atomic when a previous compiled block
/// left raw inline-RAM stores in the deferred host commit log. The bytes are already visible to the
/// next load, but reservation invalidation is host-owned; entering LR/SC/AMO before the commit would
/// let the atomic observe stale reservation state. The caller resumes at this block after the
/// executor commits the pending records.
fn emit_pending_store_entry_barrier(f: &mut FuncBuilder, regs: &Regs, abi: &Abi) {
    if !(abi.direct_chain && abi.store_log_capacity > 0) {
        return;
    }
    f.local_get(STATE_BASE);
    f.i64_load(ALIGN8, abi.store_log_count);
    f.i64_eqz();
    f.i32_eqz();
    f.if_(BlockType::Empty);
    writeback(f, regs, abi);
    write_pc_local(f, abi, regs.entry_local);
    write_reason(f, abi, ExitCode::Budget);
    f.i32_const(ExitCode::Budget as i32);
    f.return_();
    f.end();
}

/// In the middle of a block, stop before an atomic if an earlier raw store still needs its host
/// commit. `retired_before` is the exact prefix that has already executed in this function, so the
/// normal JIT exit accounting can resume at the atomic PC without replaying that prefix.
fn emit_pending_store_atomic_barrier(
    f: &mut FuncBuilder,
    regs: &Regs,
    abi: &Abi,
    pc: u64,
    retired_before: u64,
) {
    if !(abi.direct_chain && abi.store_log_capacity > 0) {
        return;
    }
    f.local_get(STATE_BASE);
    f.i64_load(ALIGN8, abi.store_log_count);
    f.i64_eqz();
    f.i32_eqz();
    f.if_(BlockType::Empty);
    writeback(f, regs, abi);
    write_pc_const(f, regs, abi, pc);
    write_reason(f, abi, ExitCode::Budget);
    record_chain_retired(f, regs, abi, retired_before);
    f.i32_const(ExitCode::Budget as i32);
    f.return_();
    f.end();
}

/// Translate one RV64I [`DecodedBlock`] into a complete WASM module (bytes). The module exports:
/// * memory `"mem"` (the CpuState + register-file region — the harness fills it before the call),
/// * function `"run"` with signature `(i32) -> i32` (the block; arg = `state_base`, ret = exit code).
///
/// and imports `env.load` / `env.store` for memory access (the E4-T11 fast path replaces these).
/// PC-relative ops (`auipc`, `jal`, branch targets, link values, fault mepc) are emitted relative to
/// the runtime-supplied entry VIRTUAL PC (`abi.entry_pc`, written before each call), NOT the block's
/// physical `phys_start` key — so translated control flow is correct under paging (virtual PC !=
/// physical key, E4-T16) and when a physically-keyed block is reused from a new virtual mapping.
pub fn translate_block(block: &DecodedBlock, abi: &Abi) -> Result<Vec<u8>, TranslateError> {
    let mut m = ModuleBuilder::new();
    // Both memory models expose the same two memory-access imports (`(va,kind)->val` load,
    // `(va,val,width)->()` store) as function indices 0 and 1. In `SoftmmuImports` mode EVERY access
    // calls them; in `InlineTlb` mode only a fast-path MISS does. Keeping the signatures identical
    // means the runtime registers one pair of host functions for both.
    let load_ty = m.add_type(FuncType::new(
        &[ValType::I64, ValType::I32],
        &[ValType::I64],
    ));
    let store_ty = m.add_type(FuncType::new(
        &[ValType::I64, ValType::I64, ValType::I32],
        &[],
    ));
    let (load_name, store_name) = match abi.mem {
        MemModel::SoftmmuImports => ("load", "store"),
        MemModel::InlineTlb => ("softmmu_load", "softmmu_store"),
        MemModel::InlineTlbLoads => ("softmmu_load", "store"),
    };
    let _l = m.import_func("env", load_name, load_ty);
    let _s = m.import_func("env", store_name, store_ty);
    debug_assert_eq!(_l, LOAD_IMPORT);
    debug_assert_eq!(_s, STORE_IMPORT);
    // E4-T14: the A-extension imports (always declared; the runtime + harness register all three).
    let amo_ty = m.add_type(FuncType::new(
        &[ValType::I64, ValType::I64, ValType::I32, ValType::I32],
        &[ValType::I64],
    ));
    let lr_ty = m.add_type(FuncType::new(
        &[ValType::I64, ValType::I32],
        &[ValType::I64],
    ));
    let sc_ty = m.add_type(FuncType::new(
        &[ValType::I64, ValType::I64, ValType::I32],
        &[ValType::I64],
    ));
    let _a = m.import_func("env", "amo", amo_ty);
    let _lr = m.import_func("env", "lr", lr_ty);
    let _sc = m.import_func("env", "sc", sc_ty);
    debug_assert_eq!(_a, AMO_IMPORT);
    debug_assert_eq!(_lr, LR_IMPORT);
    debug_assert_eq!(_sc, SC_IMPORT);
    if uses_fp_arithmetic(block) {
        add_fp_arithmetic_import(&mut m);
    }
    let from_int = uses_fp_from_int(block).then(|| add_fp_from_int_import(&mut m));
    let to_word = uses_fp_to_word(block).then(|| add_fp_to_word_import(&mut m));
    let division = uses_fp_division(block).then(|| add_fp_division_import(&mut m));
    let fmadd = uses_fp_fmadd(block).then(|| add_fp_fmadd_import(&mut m));
    let [op32, op64, flags] = add_generic_fp_imports(&mut m, core::slice::from_ref(block));
    let fp_imports = FpHelperImports {
        from_int,
        to_word,
        division,
        fmadd,
        op32,
        op64,
        flags,
    };

    let (reads, writes) = block_register_masks(block);
    let global_info = if abi.direct_chain {
        Some(add_register_globals(&mut m, reads | writes, writes))
    } else {
        None
    };
    let legacy_params = [ValType::I32];
    let direct_params = [ValType::I32, ValType::I32, ValType::I64];
    let run_params: &[ValType] = if global_info.is_some() {
        &direct_params
    } else {
        &legacy_params
    };
    let run_ty = m.add_type(FuncType::new(run_params, &[ValType::I32]));
    let run_idx = m.add_function(run_ty);
    match abi.mem {
        MemModel::SoftmmuImports => {
            // The module owns a private one-page linear memory (CpuState only); guest RAM is behind
            // the imports. Pinning max=1 makes a cached browser Uint8Array view stable: generated
            // SoftMMU code never grows this private state memory.
            m.add_memory(MemType {
                limits: Limits::bounded(1, 1),
            });
            m.export("mem", ExportKind::Memory, 0);
        }
        MemModel::InlineTlb | MemModel::InlineTlbLoads => {
            // The block accesses guest RAM directly, so it IMPORTS the one shared linear memory the
            // runtime lays out (CpuState + TLB arrays + guest RAM at the frozen offsets). Min 1 page;
            // the host supplies a memory large enough for `ram_base + ram_bytes`.
            m.import_memory(
                "env",
                "mem",
                MemType {
                    limits: Limits::new(1),
                },
            );
        }
    }
    if abi.direct_chain && abi.dynamic_chain {
        let table = m.import_table(
            "env",
            "table",
            TableType {
                elem: RefType::FuncRef,
                limits: Limits::new(1),
            },
        );
        debug_assert_eq!(table, abi.chain_table);
    }
    m.export("run", ExportKind::Func, run_idx);

    let mut f = FuncBuilder::new(run_params); // param 0 = state_base; direct batches add root flag
    emit_body(
        &mut f,
        block,
        abi,
        [None, None],
        [None, None],
        [None, None],
        [abi.dynamic_chain, abi.dynamic_chain],
        physical_host_page(abi, block.page_frame).unwrap_or(u32::MAX),
        run_ty,
        global_info,
        global_info.map(|_| 1),
        writes,
        fp_imports,
    )?;
    m.add_code(f.finish());
    Ok(m.finish())
}

fn uses_fp_arithmetic(block: &DecodedBlock) -> bool {
    translated_ops(block).iter().any(|op| {
        matches!(
            op.instr,
            Instr::FpArithS {
                op: FpArithOp::Add | FpArithOp::Mul,
                ..
            }
        )
    })
}

/// Keep modules without selected arithmetic byte-identical: only these modules
/// import the pure helper, after the five established memory/atomic functions.
fn add_fp_arithmetic_import(m: &mut ModuleBuilder) {
    let ty = m.add_type(FuncType::new(&[ValType::I32; 4], &[ValType::I64]));
    let index = m.import_func("env", "fp_arith_s", ty);
    debug_assert_eq!(index, FP_ARITH_IMPORT);
}

fn uses_fp_from_int(block: &DecodedBlock) -> bool {
    translated_ops(block)
        .iter()
        .any(|op| matches!(op.instr, Instr::FcvtFromIntS { .. }))
}

/// Index 5 in conversion-only modules; 6 when the arithmetic helper precedes
/// it. Retain the allocated index rather than assuming a fixed import layout.
fn add_fp_from_int_import(m: &mut ModuleBuilder) -> u32 {
    let ty = m.add_type(FuncType::new(
        &[ValType::I64, ValType::I32, ValType::I32],
        &[ValType::I64],
    ));
    m.import_func("env", "fp_from_int_s", ty)
}

#[derive(Clone, Copy)]
struct FpHelperImports {
    from_int: Option<u32>,
    to_word: Option<u32>,
    division: Option<u32>,
    fmadd: Option<u32>,
    /// Generic packed-result helper (`env.fp_op32`) for the remaining F/D families.
    op32: Option<u32>,
    /// Generic 64-bit-result helper (`env.fp_op64`) and its flag mailbox (`env.fp_flags`).
    op64: Option<u32>,
    flags: Option<u32>,
}

/// Declare the generic F/D helpers a module needs. They are appended after every established
/// single-precision helper, and only when used, so modules without these ops keep their exact
/// previous import and function indices.
fn add_generic_fp_imports(m: &mut ModuleBuilder, blocks: &[DecodedBlock]) -> [Option<u32>; 3] {
    let uses = |kind: fp_ext::Helper| {
        blocks.iter().any(|b| {
            translated_ops(b)
                .iter()
                .any(|op| fp_ext::helper_for(&op.instr) == Some(kind))
        })
    };
    let op32 = uses(fp_ext::Helper::Op32).then(|| {
        let ty = m.add_type(FuncType::new(
            &[
                ValType::I32,
                ValType::I64,
                ValType::I64,
                ValType::I64,
                ValType::I32,
            ],
            &[ValType::I64],
        ));
        m.import_func("env", "fp_op32", ty)
    });
    let (op64, flags) = if uses(fp_ext::Helper::Op64) {
        let ty = m.add_type(FuncType::new(
            &[
                ValType::I32,
                ValType::I64,
                ValType::I64,
                ValType::I64,
                ValType::I32,
            ],
            &[ValType::I64],
        ));
        let op64 = m.import_func("env", "fp_op64", ty);
        let flags_ty = m.add_type(FuncType::new(&[], &[ValType::I32]));
        (Some(op64), Some(m.import_func("env", "fp_flags", flags_ty)))
    } else {
        (None, None)
    };
    [op32, op64, flags]
}

fn uses_fp_to_word(block: &DecodedBlock) -> bool {
    translated_ops(block).iter().any(|op| {
        matches!(
            op.instr,
            Instr::FcvtToIntS {
                width: FpIntWidth::W | FpIntWidth::Wu,
                ..
            }
        )
    })
}

/// Each optional helper precedes defined functions. Keep its allocated index:
/// to-word is 5 alone, 6 with one earlier helper, or 7 with both earlier helpers.
fn add_fp_to_word_import(m: &mut ModuleBuilder) -> u32 {
    let ty = m.add_type(FuncType::new(&[ValType::I32; 3], &[ValType::I64]));
    m.import_func("env", "fp_to_word_s", ty)
}

fn uses_fp_division(block: &DecodedBlock) -> bool {
    translated_ops(block).iter().any(|op| {
        matches!(
            op.instr,
            Instr::FpArithS {
                op: FpArithOp::Div,
                ..
            }
        )
    })
}

/// Keep modules without division unchanged. Allocate this helper after any
/// arithmetic/from-integer/to-word imports, retaining its actual call index.
fn add_fp_division_import(m: &mut ModuleBuilder) -> u32 {
    let ty = m.add_type(FuncType::new(&[ValType::I32; 3], &[ValType::I64]));
    m.import_func("env", "fp_div_s", ty)
}

fn uses_fp_fmadd(block: &DecodedBlock) -> bool {
    translated_ops(block).iter().any(|op| {
        matches!(
            op.instr,
            Instr::FpFusedS {
                op: FpFusedOp::Madd,
                ..
            }
        )
    })
}

/// Append only when FMADD.S occurs. Modules without it retain their previous
/// import and defined-function indices, including mixed earlier FP helpers.
fn add_fp_fmadd_import(m: &mut ModuleBuilder) -> u32 {
    let ty = m.add_type(FuncType::new(&[ValType::I32; 4], &[ValType::I64]));
    m.import_func("env", "fp_fmadd_s", ty)
}

/// The third parameter in the browser direct-chain function signature. Host and cross-module
/// entries pass zero here and load the virtual entry PC from the shared handoff; same-module direct
/// callers pass their already-computed successor PC and avoid a state-memory round trip.
const DIRECT_ENTRY_PC_PARAM: u32 = 2;

fn add_register_mask(mask: &mut u32, register: u8) {
    if register != 0 {
        *mask |= 1_u32 << u32::from(register);
    }
}

/// Return the source and destination register masks for the translated portion of a block. The
/// masks are also used at batch scope: a root entry initializes the union of both masks, and a
/// host/cross-module exit writes the destination union back to the shared state image.
fn block_register_masks(block: &DecodedBlock) -> (u32, u32) {
    use Instr::*;
    let mut reads = 0;
    let mut writes = 0;
    // Only the translated prefix executes; a partial block's untranslated op runs in the
    // interpreter after the compiled function has returned.
    for op in translated_ops(block) {
        match op.instr {
            Flw { rs1, .. } | Fld { rs1, .. } | Fsw { rs1, .. } | Fsd { rs1, .. } => {
                // The address is an X register; neither the FP destination nor
                // the FP store source belongs in the integer batch globals.
                add_register_mask(&mut reads, rs1);
            }
            FmvXW { rd, .. }
            | FpCmpS { rd, .. }
            | FcvtToIntS { rd, .. }
            | FclassS { rd, .. }
            | FmvXD { rd, .. }
            | FpCmpD { rd, .. }
            | FclassD { rd, .. }
            | FcvtToIntD { rd, .. } => add_register_mask(&mut writes, rd),
            FmvWX { rs1, .. }
            | FcvtFromIntS { rs1, .. }
            | FmvDX { rs1, .. }
            | FcvtFromIntD { rs1, .. } => add_register_mask(&mut reads, rs1),
            // Inline fflags/frm/fcsr accesses (the only translated Zicsr ops).
            Csrrw { rd, rs1, .. } | Csrrs { rd, rs1, .. } | Csrrc { rd, rs1, .. } => {
                add_register_mask(&mut reads, rs1);
                add_register_mask(&mut writes, rd);
            }
            Csrrwi { rd, .. } | Csrrsi { rd, .. } | Csrrci { rd, .. } => {
                add_register_mask(&mut writes, rd)
            }
            Lui { rd, .. } | Auipc { rd, .. } | Jal { rd, .. } => {
                add_register_mask(&mut writes, rd);
            }
            Jalr { rd, rs1, .. } => {
                add_register_mask(&mut reads, rs1);
                add_register_mask(&mut writes, rd);
            }
            Beq { rs1, rs2, .. }
            | Bne { rs1, rs2, .. }
            | Blt { rs1, rs2, .. }
            | Bge { rs1, rs2, .. }
            | Bltu { rs1, rs2, .. }
            | Bgeu { rs1, rs2, .. }
            | Sb { rs1, rs2, .. }
            | Sh { rs1, rs2, .. }
            | Sw { rs1, rs2, .. }
            | Sd { rs1, rs2, .. } => {
                add_register_mask(&mut reads, rs1);
                add_register_mask(&mut reads, rs2);
            }
            Lb { rd, rs1, .. }
            | Lh { rd, rs1, .. }
            | Lw { rd, rs1, .. }
            | Ld { rd, rs1, .. }
            | Lbu { rd, rs1, .. }
            | Lhu { rd, rs1, .. }
            | Lwu { rd, rs1, .. }
            | Addi { rd, rs1, .. }
            | Slti { rd, rs1, .. }
            | Sltiu { rd, rs1, .. }
            | Xori { rd, rs1, .. }
            | Ori { rd, rs1, .. }
            | Andi { rd, rs1, .. }
            | Slli { rd, rs1, .. }
            | Srli { rd, rs1, .. }
            | Srai { rd, rs1, .. }
            | Addiw { rd, rs1, .. }
            | Slliw { rd, rs1, .. }
            | Srliw { rd, rs1, .. }
            | Sraiw { rd, rs1, .. } => {
                add_register_mask(&mut reads, rs1);
                add_register_mask(&mut writes, rd);
            }
            Add { rd, rs1, rs2 }
            | Sub { rd, rs1, rs2 }
            | Sll { rd, rs1, rs2 }
            | Slt { rd, rs1, rs2 }
            | Sltu { rd, rs1, rs2 }
            | Xor { rd, rs1, rs2 }
            | Srl { rd, rs1, rs2 }
            | Sra { rd, rs1, rs2 }
            | Or { rd, rs1, rs2 }
            | And { rd, rs1, rs2 }
            | Addw { rd, rs1, rs2 }
            | Subw { rd, rs1, rs2 }
            | Sllw { rd, rs1, rs2 }
            | Srlw { rd, rs1, rs2 }
            | Sraw { rd, rs1, rs2 }
            | Mul { rd, rs1, rs2 }
            | Mulh { rd, rs1, rs2 }
            | Mulhsu { rd, rs1, rs2 }
            | Mulhu { rd, rs1, rs2 }
            | Div { rd, rs1, rs2 }
            | Divu { rd, rs1, rs2 }
            | Rem { rd, rs1, rs2 }
            | Remu { rd, rs1, rs2 }
            | Mulw { rd, rs1, rs2 }
            | Divw { rd, rs1, rs2 }
            | Divuw { rd, rs1, rs2 }
            | Remw { rd, rs1, rs2 }
            | Remuw { rd, rs1, rs2 }
            | ScW { rd, rs1, rs2, .. }
            | ScD { rd, rs1, rs2, .. }
            | AmoW { rd, rs1, rs2, .. }
            | AmoD { rd, rs1, rs2, .. } => {
                add_register_mask(&mut reads, rs1);
                add_register_mask(&mut reads, rs2);
                add_register_mask(&mut writes, rd);
            }
            LrW { rd, rs1, .. } | LrD { rd, rs1, .. } => {
                add_register_mask(&mut reads, rs1);
                add_register_mask(&mut writes, rd);
            }
            _ => {}
        }
    }
    (reads, writes)
}

/// Add one mutable i64 global for each guest register used by a direct-chain batch. x0 remains the
/// architectural constant zero; globals are initialized to zero and loaded from `CpuState` by a
/// host/root entry before the first instruction executes.
fn add_register_globals(m: &mut ModuleBuilder, entry_mask: u32, writeback_mask: u32) -> GlobalInfo {
    let mut globals = [0; 32];
    for slot in globals.iter_mut().skip(1) {
        *slot = m.add_global(
            GlobalType {
                val: ValType::I64,
                mutability: Mutability::Var,
            },
            alloc::vec![0x42, 0x00], // i64.const 0
        );
    }
    let chain_budget = m.add_global(
        GlobalType {
            val: ValType::I64,
            mutability: Mutability::Var,
        },
        alloc::vec![0x42, 0x00], // i64.const 0
    );
    let chain_depth = m.add_global(
        GlobalType {
            val: ValType::I64,
            mutability: Mutability::Var,
        },
        alloc::vec![0x42, 0x00], // i64.const 0
    );
    let chain_enabled = m.add_global(
        GlobalType {
            val: ValType::I32,
            mutability: Mutability::Var,
        },
        alloc::vec![0x41, 0x00], // i32.const 0
    );
    let dirty = m.add_global(
        GlobalType {
            val: ValType::I32,
            mutability: Mutability::Var,
        },
        alloc::vec![0x41, 0x00], // i32.const 0
    );
    GlobalInfo {
        registers: globals,
        entry_mask,
        writeback_mask,
        chain_budget,
        chain_depth,
        chain_enabled,
        dirty,
    }
}

/// Load the frozen register image only for a host/cross-module entry. A direct in-module successor
/// receives `root_local == 0` and continues using the globals left live by its caller.
fn emit_load_globals_if_root(f: &mut FuncBuilder, regs: &Regs, abi: &Abi) {
    let (Some(globals), Some(root_local)) = (regs.globals, regs.root_local) else {
        return;
    };
    f.local_get(root_local);
    f.i32_eqz();
    f.i32_eqz();
    f.if_(BlockType::Empty);
    if let Some(chain_budget_global) = regs.chain_budget_global {
        f.local_get(STATE_BASE);
        f.i64_load(ALIGN8, abi.chain_budget);
        f.global_set(chain_budget_global);
        f.local_get(STATE_BASE);
        f.i64_load(ALIGN8, abi.chain_depth);
        f.global_set(
            regs.chain_depth_global
                .expect("direct globals include depth"),
        );
        f.local_get(STATE_BASE);
        f.i32_load8_u(0, abi.chain_enabled);
        f.global_set(
            regs.chain_enabled_global
                .expect("direct globals include enabled flag"),
        );
        // Preserve writes already materialized by a caller in another module. A fresh host entry
        // starts with zero because `begin_chain` clears this word; a cross-module table call must
        // union its own destinations with the caller's mask before the final host commit.
        f.local_get(STATE_BASE);
        f.i32_load(0, abi.chain_reg_dirty);
        f.global_set(regs.dirty_global.expect("direct globals include dirty"));
    }
    for r in 1..32u8 {
        if regs.entry_mask & (1_u32 << u32::from(r)) != 0 {
            f.local_get(STATE_BASE);
            f.i64_load(ALIGN8, abi.xreg_base + u32::from(r) * 8);
            f.global_set(globals[r as usize]);
        }
    }
    f.end();
}

fn emit_chain_budget_get(f: &mut FuncBuilder, regs: &Regs, abi: &Abi) {
    if let Some(global) = regs.chain_budget_global {
        f.global_get(global);
    } else {
        f.local_get(STATE_BASE);
        f.i64_load(ALIGN8, abi.chain_budget);
    }
}

fn emit_chain_budget_set(f: &mut FuncBuilder, regs: &Regs, abi: &Abi) {
    if let Some(global) = regs.chain_budget_global {
        f.global_set(global);
    } else {
        f.local_get(STATE_BASE);
        f.i64_store(ALIGN8, abi.chain_budget);
    }
}

fn emit_chain_depth_get(f: &mut FuncBuilder, regs: &Regs, abi: &Abi) {
    if let Some(global) = regs.chain_depth_global {
        f.global_get(global);
    } else {
        f.local_get(STATE_BASE);
        f.i64_load(ALIGN8, abi.chain_depth);
    }
}

fn emit_chain_depth_set(f: &mut FuncBuilder, regs: &Regs, abi: &Abi) {
    if let Some(global) = regs.chain_depth_global {
        f.global_set(global);
    } else {
        f.local_get(STATE_BASE);
        f.i64_store(ALIGN8, abi.chain_depth);
    }
}

fn emit_chain_enabled_get(f: &mut FuncBuilder, regs: &Regs, abi: &Abi) {
    if let Some(global) = regs.chain_enabled_global {
        f.global_get(global);
    } else {
        f.local_get(STATE_BASE);
        f.i32_load8_u(0, abi.chain_enabled);
    }
}

/// Keep the generated chain budget/depth observable to the Rust executor before a host or
/// cross-module boundary. Same-module direct calls intentionally leave these values in globals.
fn emit_chain_state_writeback(f: &mut FuncBuilder, regs: &Regs, abi: &Abi) {
    let Some(chain_budget_global) = regs.chain_budget_global else {
        return;
    };
    f.local_get(STATE_BASE);
    f.global_get(chain_budget_global);
    f.i64_store(ALIGN8, abi.chain_budget);
    f.local_get(STATE_BASE);
    f.global_get(
        regs.chain_depth_global
            .expect("direct globals include depth"),
    );
    f.i64_store(ALIGN8, abi.chain_depth);
}

/// Accumulate the statically known destination registers of one generated function. This runs once
/// per function entry, not once per guest instruction; the host uses the resulting mask to avoid
/// copying untouched register words back into `Hart` at every browser boundary.
fn emit_mark_block_writes(f: &mut FuncBuilder, regs: &Regs, write_mask: u32) {
    let Some(dirty) = regs.dirty_global else {
        return;
    };
    f.global_get(dirty);
    f.i32_const(write_mask as i32);
    f.i32_or();
    f.global_set(dirty);
}

/// E4-T19: translate a GROUP of blocks (a connected component of the observed-edge graph) into ONE
/// WASM module exporting one function per block (`run0`, `run1`, …) plus the shared memory `mem`.
/// This is the batching unit (`docs/jit-architecture.md` §7): K blocks share a single Module +
/// Instance, amortizing the per-Module/`WebAssembly.compile` fixed cost the browser is bound by.
///
/// `intra[i][e]` is `Some(local)` iff block `i`'s outgoing edge `e` (0 = taken / sole / fall-through,
/// 1 = a conditional branch's not-taken side) targets another block `local` IN THIS SAME group — in
/// which case that edge is lowered to a DIRECT `call run{local}` (opcode `0x10`, NOT `call_indirect`
/// `0x11`), gated by the `chain_enabled` header flag (§ABI). Cross-batch / dynamic edges are
/// `None`; when static edge slots are supplied, a statically-known cross-batch edge loads its
/// edge-local one-based funcref-table index from the shared map. Computed `jalr` edges retain the
/// guarded virtual-target cache. `static_dynamic[e]` records whether a static edge may take the
/// edge-local chain path; it is false for a `FENCE.I` successor, which must return to the host
/// before any post-fence code executes.
///
/// Returns `Unsupported` if ANY block contains an out-of-scope op (the caller falls back to
/// installing the supported blocks singly), so a partly-untranslatable group never yields a
/// half-built module.
pub fn translate_batch(
    blocks: &[DecodedBlock],
    abi: &Abi,
    intra: &[[Option<usize>; 2]],
) -> Result<Vec<u8>, TranslateError> {
    translate_batch_with_static_slots(blocks, abi, intra, None)
}

/// E4-T35: translate a batch with optional executor-owned static-edge slot reservations. When
/// `static_slots` is present, `static_slots[i]` is the two-edge slot pair reserved for `blocks[i]`;
/// statically-known exits that leave the batch load their one-based funcref index from that pair and
/// call the shared table directly after the host has linked the edge. A missing/zero reservation
/// keeps the E4-T34 virtual-target cache path available, which is useful for standalone translator
/// callers and preserves the frozen ABI.
pub fn translate_batch_with_static_slots(
    blocks: &[DecodedBlock],
    abi: &Abi,
    intra: &[[Option<usize>; 2]],
    static_slots: Option<&[u32]>,
) -> Result<Vec<u8>, TranslateError> {
    debug_assert_eq!(blocks.len(), intra.len());
    if let Some(static_slots) = static_slots {
        debug_assert_eq!(blocks.len(), static_slots.len());
    }
    // Pre-flight the WHOLE group first: one out-of-scope op fails the batch cleanly.
    for block in blocks {
        if !is_translatable(block) {
            return Err(TranslateError::Unsupported);
        }
    }
    let mut m = ModuleBuilder::new();
    let load_ty = m.add_type(FuncType::new(
        &[ValType::I64, ValType::I32],
        &[ValType::I64],
    ));
    let store_ty = m.add_type(FuncType::new(
        &[ValType::I64, ValType::I64, ValType::I32],
        &[],
    ));
    let (load_name, store_name) = match abi.mem {
        MemModel::SoftmmuImports => ("load", "store"),
        MemModel::InlineTlb => ("softmmu_load", "softmmu_store"),
        MemModel::InlineTlbLoads => ("softmmu_load", "store"),
    };
    m.import_func("env", load_name, load_ty);
    m.import_func("env", store_name, store_ty);
    let amo_ty = m.add_type(FuncType::new(
        &[ValType::I64, ValType::I64, ValType::I32, ValType::I32],
        &[ValType::I64],
    ));
    let lr_ty = m.add_type(FuncType::new(
        &[ValType::I64, ValType::I32],
        &[ValType::I64],
    ));
    let sc_ty = m.add_type(FuncType::new(
        &[ValType::I64, ValType::I64, ValType::I32],
        &[ValType::I64],
    ));
    m.import_func("env", "amo", amo_ty);
    m.import_func("env", "lr", lr_ty);
    m.import_func("env", "sc", sc_ty);
    if blocks.iter().any(uses_fp_arithmetic) {
        add_fp_arithmetic_import(&mut m);
    }
    let fp_imports = FpHelperImports {
        from_int: blocks
            .iter()
            .any(uses_fp_from_int)
            .then(|| add_fp_from_int_import(&mut m)),
        to_word: blocks
            .iter()
            .any(uses_fp_to_word)
            .then(|| add_fp_to_word_import(&mut m)),
        division: blocks
            .iter()
            .any(uses_fp_division)
            .then(|| add_fp_division_import(&mut m)),
        fmadd: blocks
            .iter()
            .any(uses_fp_fmadd)
            .then(|| add_fp_fmadd_import(&mut m)),
        op32: None,
        op64: None,
        flags: None,
    };
    let [op32, op64, flags] = add_generic_fp_imports(&mut m, blocks);
    let fp_imports = FpHelperImports {
        op32,
        op64,
        flags,
        ..fp_imports
    };

    let (entry_mask, writeback_mask) = blocks.iter().fold((0, 0), |(entry, writeback), block| {
        let (reads, writes) = block_register_masks(block);
        (entry | reads | writes, writeback | writes)
    });
    let global_info = if abi.direct_chain {
        Some(add_register_globals(&mut m, entry_mask, writeback_mask))
    } else {
        None
    };
    let legacy_params = [ValType::I32];
    let direct_params = [ValType::I32, ValType::I32, ValType::I64];
    let run_params: &[ValType] = if global_info.is_some() {
        &direct_params
    } else {
        &legacy_params
    };
    let run_ty = m.add_type(FuncType::new(run_params, &[ValType::I32]));
    if abi.direct_chain && abi.dynamic_chain {
        let table = m.import_table(
            "env",
            "table",
            TableType {
                elem: RefType::FuncRef,
                limits: Limits::new(1),
            },
        );
        debug_assert_eq!(table, abi.chain_table);
    }
    // Capture actual indices: the optional FP helper shifts every definition.
    let run_indices: Vec<_> = (0..blocks.len()).map(|_| m.add_function(run_ty)).collect();
    match abi.mem {
        MemModel::SoftmmuImports => {
            m.add_memory(MemType {
                // See `translate_block`: a fixed private memory is the browser view-lifetime
                // contract. InlineTlb's imported guest memory deliberately remains growable.
                limits: Limits::bounded(1, 1),
            });
            m.export("mem", ExportKind::Memory, 0);
        }
        MemModel::InlineTlb | MemModel::InlineTlbLoads => {
            m.import_memory(
                "env",
                "mem",
                MemType {
                    limits: Limits::new(1),
                },
            );
        }
    }
    // Export each block function under a stable per-index name the executor looks up.
    let mut name = alloc::string::String::new();
    for (i, &index) in run_indices.iter().enumerate() {
        use core::fmt::Write;
        name.clear();
        let _ = write!(name, "run{i}");
        m.export(&name, ExportKind::Func, index);
    }
    // Emit each block body, resolving its intra-group successors to concrete wasm func indices.
    for (i, block) in blocks.iter().enumerate() {
        let resolved = [
            intra[i][0]
                .filter(|&l| !abi.direct_chain || !ends_with_fence_i(&blocks[l]))
                .map(|l| run_indices[l]),
            intra[i][1]
                .filter(|&l| !abi.direct_chain || !ends_with_fence_i(&blocks[l]))
                .map(|l| run_indices[l]),
        ];
        let static_dynamic = [
            intra[i][0].is_none() || intra[i][0].is_some_and(|l| !ends_with_fence_i(&blocks[l])),
            intra[i][1].is_none() || intra[i][1].is_some_and(|l| !ends_with_fence_i(&blocks[l])),
        ];
        let static_links = static_slots
            .and_then(|slots| slots.get(i).copied())
            .filter(|_| abi.direct_chain && abi.static_chain && abi.static_map_base != 0)
            .map(|slot| {
                let table_base = abi
                    .static_map_base
                    .checked_add(
                        slot.checked_mul(8)
                            .expect("static link slot offset overflow"),
                    )
                    .expect("static link address overflow");
                let authority_base = (abi.static_authority_base != 0).then(|| {
                    abi.static_authority_base
                        .checked_add(
                            slot.checked_mul(8)
                                .expect("static authority slot offset overflow"),
                        )
                        .expect("static authority address overflow")
                });
                [
                    Some(StaticLink {
                        table: table_base,
                        authority: authority_base,
                    }),
                    Some(StaticLink {
                        table: table_base + 4,
                        authority: authority_base.map(|base| base + 4),
                    }),
                ]
            })
            .unwrap_or([None, None]);
        let source_host_page = physical_host_page(abi, block.page_frame).unwrap_or(u32::MAX);
        let (_, writes) = block_register_masks(block);
        let mut f = FuncBuilder::new(run_params);
        emit_body(
            &mut f,
            block,
            abi,
            resolved,
            [
                intra[i][0]
                    .filter(|&l| !abi.direct_chain || !ends_with_fence_i(&blocks[l]))
                    .map(|l| translated_len(&blocks[l]) as u64),
                intra[i][1]
                    .filter(|&l| !abi.direct_chain || !ends_with_fence_i(&blocks[l]))
                    .map(|l| translated_len(&blocks[l]) as u64),
            ],
            static_links,
            static_dynamic,
            source_host_page,
            run_ty,
            global_info,
            global_info.map(|_| 1),
            writes,
            fp_imports,
        )?;
        m.add_code(f.finish());
    }
    Ok(m.finish())
}

/// Whether every operation in `block` is in the browser translator's supported set.
///
/// The browser batch installer uses this probe before assembling a module. Keeping an
/// unsupported nomination out of an otherwise-valid group preserves the group's fixed-cost
/// amortization; the unsupported block remains on the interpreter path and is never published as
/// a compiled target.
pub fn is_translatable(block: &DecodedBlock) -> bool {
    translated_len(block) != 0
}

/// Number of leading ops of `block` the translator compiles: the whole block, or the prefix before
/// its first untranslatable op. A partial block's compiled function ends with a precise
/// [`ExitCode::CallInterp`] exit at that op, which the run loop interprets as the continuation of
/// the same decoded block. Today every untranslatable op is a block-ending system instruction
/// (`mret`/`sret`/`wfi`/`sfence.vma` or a non-FP CSR access), so the prefix is everything before
/// the block's terminator.
pub fn translated_len(block: &DecodedBlock) -> usize {
    block
        .ops
        .iter()
        .position(|op| !supported(&op.instr))
        .unwrap_or(block.ops.len())
}

fn translated_ops(block: &DecodedBlock) -> &[MicroOp] {
    &block.ops[..translated_len(block)]
}

/// Whether the compiled code for `block` can touch FP state at all: some translated op is an F/D
/// instruction or an inline `fflags`/`frm`/`fcsr` access. Generated code for any other block never
/// reads or writes the FPR image or the FP state word, so a private-memory executor may skip
/// transferring them (see `wasm_vm_core::jit::prepare_module_state`).
pub fn block_uses_fp(block: &DecodedBlock) -> bool {
    translated_ops(block).iter().any(|op| is_fp(&op.instr))
}

/// The first untranslatable op of `block` as `(index, mnemonic)`, or `None` when the whole block
/// translates. Diagnostic only (the JIT coverage ledger).
pub fn first_untranslated(block: &DecodedBlock) -> Option<(usize, &'static str)> {
    let index = translated_len(block);
    block
        .ops
        .get(index)
        .map(|op| (index, untranslated_mnemonic(&op.instr)))
}

/// Human-readable name of an untranslatable op for the coverage histogram. CSR accesses are named
/// by CSR because the per-register mix is what decides the next coverage investment.
pub fn untranslated_mnemonic(instr: &Instr) -> &'static str {
    use Instr::*;
    match *instr {
        Mret => "mret",
        Sret => "sret",
        Wfi => "wfi",
        SfenceVma { .. } => "sfence.vma",
        Csrrw { csr, .. }
        | Csrrs { csr, .. }
        | Csrrc { csr, .. }
        | Csrrwi { csr, .. }
        | Csrrsi { csr, .. }
        | Csrrci { csr, .. } => match csr {
            0x100 => "csr:sstatus",
            0x104 => "csr:sie",
            0x105 => "csr:stvec",
            0x106 => "csr:scounteren",
            0x140 => "csr:sscratch",
            0x141 => "csr:sepc",
            0x142 => "csr:scause",
            0x143 => "csr:stval",
            0x144 => "csr:sip",
            0x180 => "csr:satp",
            0x300 => "csr:mstatus",
            0x304 => "csr:mie",
            0x305 => "csr:mtvec",
            0x340 => "csr:mscratch",
            0x341 => "csr:mepc",
            0x342 => "csr:mcause",
            0x343 => "csr:mtval",
            0x344 => "csr:mip",
            0xc00 => "csr:cycle",
            0xc01 => "csr:time",
            0xc02 => "csr:instret",
            _ => "csr:other",
        },
        _ => "other",
    }
}

fn ends_with_fence_i(block: &DecodedBlock) -> bool {
    matches!(block.ops.last().map(|op| op.instr), Some(Instr::FenceI))
}

/// Emit the function body for `block` into `f`. `intra[e]` is the wasm function index of the
/// same-module successor for edge `e` (0 = taken/sole/fall-through, 1 = branch not-taken), or `None`
/// when the edge leaves the batch / is dynamic (a `jalr` target). `static_links[e]` is the reserved
/// shared-memory word for a statically-known cross-batch edge, while `static_dynamic[e]` allows that
/// edge to take the edge-local chain path. Computed `jalr` edges continue to use the dynamic virtual
/// target cache. `source_host_page` is the physical page containing this block in the shared wasm
/// memory; it lets E4-T36 keep same-page links on the E4-T35 path and guard only cross-page links.
#[allow(clippy::too_many_arguments)]
fn emit_body(
    f: &mut FuncBuilder,
    block: &DecodedBlock,
    abi: &Abi,
    intra: [Option<u32>; 2],
    intra_nops: [Option<u64>; 2],
    static_links: [Option<StaticLink>; 2],
    static_dynamic: [bool; 2],
    source_host_page: u32,
    run_ty: u32,
    global_info: Option<GlobalInfo>,
    root_local: Option<u32>,
    block_write_mask: u32,
    fp_imports: FpHelperImports,
) -> Result<(), TranslateError> {
    // Pre-flight: reject any out-of-scope op before emitting a single byte, so a partially-emitted
    // module can never escape (the caller gets a clean Unsupported and keeps interpreting).
    if !is_translatable(block) {
        return Err(TranslateError::Unsupported);
    }

    let base_pc = block.phys_start;
    // E4-T16: load the runtime-supplied entry VIRTUAL PC into a local at the prologue. Every PC the
    // block writes is computed relative to it (see `push_pc_rel`), so the compiled block is correct
    // under paging (guest virtual PC != physical block key) AND when reused from a new virtual
    // mapping. Emitted first, so it is always initialized before any branch.
    let entry_local = f.local(ValType::I64);
    if let Some(root_local) = root_local {
        // Same-module direct successors receive the already-computed virtual PC as an argument.
        // Root/host and cross-module entries pass root=1 and continue to use the shared handoff,
        // preserving the physical-keyed/virtual-PC reuse contract at every external boundary.
        f.local_get(root_local);
        f.i32_eqz();
        f.if_(BlockType::Value(ValType::I64));
        f.local_get(DIRECT_ENTRY_PC_PARAM);
        f.else_();
        f.local_get(STATE_BASE);
        f.i64_load(ALIGN8, abi.entry_pc);
        f.end();
    } else {
        f.local_get(STATE_BASE);
        f.i64_load(ALIGN8, abi.entry_pc);
    }
    f.local_set(entry_local);
    let chain_start = if abi.direct_chain {
        let local = f.local(ValType::I64);
        f.local_get(STATE_BASE);
        f.i64_load(ALIGN8, abi.chain_retired);
        f.local_set(local);
        Some(local)
    } else {
        None
    };
    let mut regs = Regs::new(base_pc, entry_local, chain_start, global_info, root_local);
    emit_load_globals_if_root(f, &regs, abi);
    let mut pc = base_pc;
    let n = block.ops.len();
    // Compiled prefix length: the whole block, or the ops before the first untranslatable one.
    let translated = translated_len(block);
    let ops = &block.ops[..translated];
    if ops.iter().any(|op| is_atomic(&op.instr)) {
        emit_pending_store_entry_barrier(f, &regs, abi);
    }
    if abi.direct_chain {
        emit_chain_prologue_for_entry(f, &regs, abi, translated as u64, root_local);
        emit_mark_block_writes(f, &regs, block_write_mask);
    }
    let mut terminated = false;
    let mut fp_checked = false;

    for (i, op) in ops.iter().enumerate() {
        if is_fp(&op.instr) && !fp_checked {
            emit_fp_guard(f, &regs, abi, pc, op.raw, i as u64);
            fp_checked = true;
        }
        if let Some(rm) = fp_ext::checked_rm(&op.instr) {
            // `Hart::execute` resolves rm (static reserved 5/6, or dynamic frm >= 5) before
            // reading any source; trap precisely at this PC with only the prefix retired.
            push_rounding_mode(f, abi, rm);
            f.i32_const(4);
            f.i32_gt_u();
            f.if_(BlockType::Empty);
            emit_fp_illegal_exit(f, &regs, abi, pc, op.raw, i as u64);
            f.end();
        }
        let len = op.len as u64;
        let pc_next = pc.wrapping_add(len);
        let last = i == n - 1;
        if is_terminator(&op.instr) {
            if !last {
                return Err(TranslateError::Malformed);
            }
            emit_terminator(
                f,
                &mut regs,
                abi,
                op.instr,
                pc,
                pc_next,
                intra,
                intra_nops,
                static_links,
                static_dynamic,
                source_host_page,
                n as u64,
                run_ty,
            );
            terminated = true;
        } else {
            emit_alu(f, &mut regs, abi, op.instr, pc, fp_imports, i as u64);
        }
        pc = pc_next;
    }

    if translated < n {
        // Partial block: hand the first untranslated op to the interpreter precisely at its PC,
        // naming this decoded block and op index so the run loop resumes the block cursor there.
        let info = ((translated as u64) << 56) | (block.phys_start & ((1_u64 << 56) - 1));
        writeback(f, &regs, abi);
        write_pc_const(f, &regs, abi, pc);
        record_chain_retired(f, &regs, abi, translated as u64);
        write_info_const(f, abi, info as i64);
        write_reason(f, abi, ExitCode::CallInterp);
        f.i32_const(ExitCode::CallInterp as i32);
        f.return_();
        return Ok(());
    }

    // Fall-through block (128-op cap / page edge with no architectural terminator): resume at the
    // byte after the block (edge 0, the sole successor).
    if !terminated {
        let end_pc = base_pc.wrapping_add(block.total_len);
        emit_exit(
            f,
            &regs,
            abi,
            ExitCode::Fallthrough,
            PcSrc::Const(end_pc),
            intra[0],
            intra_nops[0],
            static_links[0],
            static_dynamic[0],
            source_host_page,
            n as u64,
            run_ty,
        );
    }

    Ok(())
}

/// Where a block's resume PC comes from at an exit: a compile-time constant (virtual, PC-relative)
/// or an already-materialized WASM local (a `jalr` register target).
enum PcSrc {
    Const(u64),
    Local(u32),
}

/// One reserved edge-local table word and its optional E4-T36 authority word. The authority is
/// deliberately optional so the frozen translator and its native differential harness retain the
/// exact E4-T35 ABI when no executor-owned EXEC-TLB map is supplied.
#[derive(Clone, Copy)]
struct StaticLink {
    table: u32,
    authority: Option<u32>,
}

fn physical_host_page(abi: &Abi, page_frame: u64) -> Option<u32> {
    let phys = page_frame.checked_shl(12)?;
    let offset = phys.checked_sub(abi.tlb.dram_base)?;
    let host = u64::from(abi.tlb.ram_base).checked_add(offset)?;
    u32::try_from(host >> 12).ok()
}

/// E4-T19/E4-T34/E4-T35: the shared exit epilogue. Writes back dirty registers, sets `exit_pc` +
/// `exit_reason`, then either returns the exit code, calls a statically-known intra-batch successor,
/// or (for browser inline batches) uses an edge-local slot for a published static successor and the
/// guarded virtual-target table for a dynamic successor. The native ABI keeps all chain paths
/// disabled.
#[allow(clippy::too_many_arguments)]
fn emit_exit(
    f: &mut FuncBuilder,
    regs: &Regs,
    abi: &Abi,
    code: ExitCode,
    pc: PcSrc,
    intra: Option<u32>,
    successor_nops: Option<u64>,
    static_link: Option<StaticLink>,
    allow_static_dynamic: bool,
    source_host_page: u32,
    retired: u64,
    run_ty: u32,
) {
    match &pc {
        PcSrc::Const(v) => write_pc_const(f, regs, abi, *v),
        PcSrc::Local(l) => write_pc_local(f, abi, *l),
    }
    write_reason(f, abi, code);
    record_chain_retired(f, regs, abi, retired);
    match (intra, pc) {
        (None, PcSrc::Local(target)) if abi.direct_chain && abi.dynamic_chain => {
            writeback(f, regs, abi);
            emit_dynamic_exit(f, regs, abi, target, code, run_ty);
        }
        (None, PcSrc::Const(_))
            if static_link.is_some()
                && allow_static_dynamic
                && abi.direct_chain
                && abi.dynamic_chain
                && abi.static_chain =>
        {
            // The edge-local word is an executor-owned one-based table index. A zero word is a
            // cold/unlinked edge and returns the already-recorded exit code without probing the
            // virtual-target cache.
            writeback(f, regs, abi);
            emit_static_exit(
                f,
                regs,
                abi,
                static_link.expect("static edge guard checked the slot"),
                source_host_page,
                code,
                run_ty,
            );
        }
        (None, PcSrc::Const(_))
            if allow_static_dynamic && abi.direct_chain && abi.dynamic_chain =>
        {
            // `exit_pc` already contains the exact PC-relative result. Reusing that value avoids
            // duplicating the branch/JAL/fall-through target arithmetic and follows the same
            // virtual-PC mapping contract as the ordinary host exit.
            let target = f.local(ValType::I64);
            f.local_get(STATE_BASE);
            f.i64_load(ALIGN8, abi.exit_pc);
            f.local_set(target);
            writeback(f, regs, abi);
            emit_dynamic_exit(f, regs, abi, target, code, run_ty);
        }
        (None, _) => {
            writeback(f, regs, abi);
            f.i32_const(code as i32);
            f.return_();
        }
        (Some(func_index), _) => {
            // For a same-module direct edge the caller owns the successor's fuel/depth debit and
            // passes exit_pc as an argument. The callee can therefore skip its entry prologue and
            // shared entry_pc store/load. Host/cross-module calls retain the state-backed path.
            emit_chain_enabled_get(f, regs, abi);
            f.local_get(STATE_BASE);
            f.i32_load8_u(0, abi.chain_abort);
            f.i32_eqz();
            f.i32_and();
            emit_chain_depth_get(f, regs, abi);
            f.i64_eqz();
            f.i32_eqz();
            f.i32_and();
            f.if_(BlockType::Value(ValType::I32));
            if regs.globals.is_some() {
                // Same-module direct calls keep the register globals live across the function
                // boundary. Debit the callee before entering it; its root=0 path skips the
                // duplicate budget/depth prologue and receives the virtual entry PC directly.
                let successor_nops = successor_nops.expect("direct edge must carry successor size");
                // A failed fuel check must return Budget, matching the old callee prologue. The
                // current block has already retired and exit_pc already names the unentered
                // successor, so no architectural state needs to be replayed.
                emit_chain_budget_get(f, regs, abi);
                f.i64_const(successor_nops as i64);
                f.i64_ge_u();
                f.if_(BlockType::Value(ValType::I32));
                emit_chain_budget_get(f, regs, abi);
                f.i64_const(successor_nops as i64);
                f.i64_sub();
                emit_chain_budget_set(f, regs, abi);
                emit_chain_depth_get(f, regs, abi);
                f.i64_const(1);
                f.i64_sub();
                emit_chain_depth_set(f, regs, abi);
                f.local_get(STATE_BASE);
                f.i32_const(0);
                f.local_get(STATE_BASE);
                f.i64_load(ALIGN8, abi.exit_pc);
                f.call(func_index);
                f.else_();
                writeback(f, regs, abi);
                write_reason(f, abi, ExitCode::Budget);
                f.i32_const(ExitCode::Budget as i32);
                f.end();
            } else {
                // The legacy path stores the successor PC in the frozen handoff and calls the
                // one-parameter function, exactly as before.
                f.local_get(STATE_BASE);
                f.local_get(STATE_BASE);
                f.i64_load(ALIGN8, abi.exit_pc);
                f.i64_store(ALIGN8, abi.entry_pc);
                f.local_get(STATE_BASE);
                f.call(func_index);
            }
            f.else_();
            // The direct-chain guard failed (budget, depth, or host abort), so this is the host
            // boundary. Materialize the live globals before returning to the executor.
            writeback(f, regs, abi);
            f.i32_const(code as i32);
            f.end();
            f.return_();
        }
    }
}

/// Emit the E4-T35/E4-T36 edge-local static successor path. `static_link.table` points at one
/// little-endian `u32` word in the browser executor's shared wasm memory; zero means the edge is not
/// linked and any nonzero value is a one-based index into the imported funcref table. When an
/// authority word is present, a physical page different from `source_host_page` takes the generated
/// EXEC-TLB predicate before the table call. This keeps page-local links on the E4-T35 fast path
/// while making a cross-page call prove both the current virtual-page tag and the observed PA-backed
/// host page.
fn emit_static_exit(
    f: &mut FuncBuilder,
    regs: &Regs,
    abi: &Abi,
    static_link: StaticLink,
    source_host_page: u32,
    code: ExitCode,
    run_ty: u32,
) {
    let table_index = f.local(ValType::I32);
    emit_chain_enabled_get(f, regs, abi);
    f.local_get(STATE_BASE);
    f.i32_load8_u(0, abi.chain_abort);
    f.i32_eqz();
    f.i32_and();
    emit_chain_depth_get(f, regs, abi);
    f.i64_eqz();
    f.i32_eqz();
    f.i32_and();
    f.i32_const(static_link.table as i32);
    f.i32_load(2, 0);
    f.local_tee(table_index);
    f.i32_eqz();
    f.i32_eqz();
    f.i32_and();
    if let Some(authority) = static_link.authority {
        let expected_host_page = f.local(ValType::I32);
        f.i32_const(authority as i32);
        f.i32_load(2, 0);
        f.local_tee(expected_host_page);
        f.i32_const(source_host_page as i32);
        f.i32_ne();
        f.if_(BlockType::Value(ValType::I32));
        let target = f.local(ValType::I64);
        f.local_get(STATE_BASE);
        f.i64_load(ALIGN8, abi.exit_pc);
        f.local_set(target);
        emit_exec_target_predicate(f, abi, target, expected_host_page);
        f.else_();
        // The target is on the same physical page as the source. The already-authoritative
        // physical block identity is enough; no second virtual-page probe is needed on this edge.
        f.i32_const(1);
        f.end();
        f.i32_and();
    }
    f.if_(BlockType::Value(ValType::I32));
    f.local_get(STATE_BASE);
    f.local_get(STATE_BASE);
    f.i64_load(ALIGN8, abi.exit_pc);
    f.i64_store(ALIGN8, abi.entry_pc);
    f.local_get(STATE_BASE);
    // A static cross-module call is a host boundary from the generated module's perspective, so
    // root=1 makes the callee reload the shared handoff (and keeps the direct-chain function type).
    f.i32_const(1);
    f.i64_const(0);
    f.local_get(table_index);
    f.i32_const(1);
    f.i32_sub();
    emit_chain_counter_inc(f, abi.indirect_dispatches);
    f.call_indirect(run_ty, abi.chain_table);
    f.else_();
    f.i32_const(code as i32);
    f.end();
    f.return_();
}

/// Push the generated E4-T36 EXEC-TLB predicate for the virtual target in `exit_pc`. The host
/// publishes the entry only after `Hart::fetch_phys` has succeeded, and the paired authority word
/// stores the target's shared-memory page. A stale tag, a missing execute refill, or a mapping that
/// now resolves to a different physical page therefore turns the static call into the ordinary
/// host-visible exit path.
fn emit_exec_target_predicate(
    f: &mut FuncBuilder,
    abi: &Abi,
    target: u32,
    expected_host_page: u32,
) {
    emit_chain_counter_inc(f, abi.authority_checks);
    let eaddr = f.local(ValType::I32);
    emit_slot_addr(f, &abi.tlb, target, abi.tlb.exec_base, eaddr);
    // A fetch entry has the same `{tag,addend}` shape as the load/store entries. The addend maps
    // the current target VA to the shared wasm-memory address of its observed physical page.
    emit_hit_predicate(f, target, eaddr, 1);
    emit_hit_host_addr(f, target, eaddr);
    f.i32_const(12);
    f.i32_shr_u();
    f.local_get(expected_host_page);
    f.i32_eq();
    f.i32_and();
}

/// Emit the guarded dynamic-target half of E4-T34/E4-T37. The target is a virtual `jalr` result. A
/// runtime-installed bounded set-associative PIC pairs that exact virtual PC with a live table
/// index and an optional expected host page; a miss, collision, disabled chain, import-side effect,
/// or stale EXEC-TLB authority takes the ordinary host exit. Rust owns publication and clears the
/// entry before freeing or remapping its compiled target.
fn emit_dynamic_exit(
    f: &mut FuncBuilder,
    regs: &Regs,
    abi: &Abi,
    target: u32,
    code: ExitCode,
    run_ty: u32,
) {
    let set = f.local(ValType::I32);
    let candidate = f.local(ValType::I32);
    let found = f.local(ValType::I32);
    let table_index = f.local(ValType::I32);
    let expected_host_page = (abi.dynamic_authority_base != 0).then(|| f.local(ValType::I32));

    // The browser can turn the dynamic JALR path off for a cost-control run while retaining the
    // same compiled modules. The caller has already written back dirty globals before reaching this
    // helper, so a disabled probe can return through the ordinary dispatcher immediately.
    if abi.dynamic_enabled != 0 {
        f.local_get(STATE_BASE);
        f.i32_load8_u(0, abi.dynamic_enabled);
        f.i32_eqz();
        f.if_(BlockType::Empty);
        f.i32_const(code as i32);
        f.return_();
        f.end();
    }

    emit_chain_counter_inc(f, abi.dynamic_attempts);

    // set = dynamic_map_base + (((target >> 2) ^ (target >> 12) ^ target) & mask) *
    // (16 * ways). The browser ABI uses four ways; a one-way ABI remains available to focused
    // translator tests and preserves the original monomorphic layout.
    f.local_get(target);
    f.i64_const(2);
    f.i64_shr_u();
    f.local_get(target);
    f.i64_const(12);
    f.i64_shr_u();
    f.i64_xor();
    f.local_get(target);
    f.i64_xor();
    f.i64_const(i64::from(abi.dynamic_map_mask));
    f.i64_and();
    f.i64_const(i64::from(
        16_u32.saturating_mul(abi.dynamic_map_ways.max(1)),
    ));
    f.i64_mul();
    f.i32_wrap_i64();
    f.i32_const(abi.dynamic_map_base as i32);
    f.i32_add();
    f.local_set(set);

    f.i32_const(0);
    f.local_set(found);
    let ways = abi.dynamic_map_ways.max(1);
    for way in 0..ways {
        // candidate = set + way * 16.
        f.local_get(set);
        f.i32_const((way * 16) as i32);
        f.i32_add();
        f.local_set(candidate);

        // Only the first matching way is selected. A zero table word is never a valid target, so
        // a partially published/cleared slot cannot turn into a stale call_indirect.
        f.local_get(found);
        f.i32_eqz();
        f.local_get(candidate);
        f.i64_load(ALIGN8, 0);
        f.local_get(target);
        f.i64_eq();
        f.i32_and();
        f.local_get(candidate);
        f.i64_load(ALIGN8, 8);
        f.i64_eqz();
        f.i32_eqz();
        f.i32_and();
        f.if_(BlockType::Empty);
        f.local_get(candidate);
        f.i64_load(ALIGN8, 8);
        f.i64_const(1);
        f.i64_sub();
        f.i32_wrap_i64();
        f.local_set(table_index);
        if let Some(expected_host_page) = expected_host_page {
            // The authority table is indexed by the 16-byte PIC entry, not by the set. This
            // mirrors the Rust cache's `{tag, table-index, expected-host-page}` metadata while
            // keeping the hot key/index probe compact.
            f.local_get(candidate);
            f.i32_const(abi.dynamic_map_base as i32);
            f.i32_sub();
            f.i32_const(2);
            f.i32_shr_u();
            f.i32_const(abi.dynamic_authority_base as i32);
            f.i32_add();
            f.i32_load(2, 0);
            f.local_set(expected_host_page);
        }
        f.i32_const(1);
        f.local_set(found);
        f.end();
    }

    // Guard: chain is enabled, no host-side barrier was raised, and one PIC way matched. When the
    // browser supplies authority words, the selected target must also match the generated EXEC-TLB
    // entry for the physical page observed by Rust before publication.
    emit_chain_enabled_get(f, regs, abi);
    f.local_get(STATE_BASE);
    f.i32_load8_u(0, abi.chain_abort);
    f.i32_eqz();
    f.i32_and();
    emit_chain_depth_get(f, regs, abi);
    f.i64_eqz();
    f.i32_eqz();
    f.i32_and();
    f.local_get(found);
    f.i32_and();
    if let Some(expected_host_page) = expected_host_page {
        emit_exec_target_predicate(f, abi, target, expected_host_page);
        f.i32_and();
    }
    f.if_(BlockType::Value(ValType::I32));
    emit_chain_counter_inc(f, abi.dynamic_hits);
    // The caller already wrote `exit_pc = target`; make it the callee's virtual entry PC.
    f.local_get(STATE_BASE);
    f.local_get(STATE_BASE);
    f.i64_load(ALIGN8, abi.exit_pc);
    f.i64_store(ALIGN8, abi.entry_pc);
    f.local_get(STATE_BASE);
    if abi.direct_chain {
        // A table target is a host/cross-module entry: the caller has materialized its globals and
        // the callee must reload them from the shared state image.
        f.i32_const(1);
        // Root=1 makes the callee load entry_pc from the handoff; this argument is intentionally
        // ignored but keeps the function type identical to same-module direct calls.
        f.i64_const(0);
    }
    f.local_get(table_index);
    emit_chain_counter_inc(f, abi.indirect_dispatches);
    f.call_indirect(run_ty, abi.chain_table);
    f.else_();
    emit_chain_counter_inc(f, abi.dynamic_refusals);
    f.i32_const(code as i32);
    f.end();
    f.return_();
}

/// Whether an instruction is inside E4-T09's RV64I base scope.
fn supported(instr: &Instr) -> bool {
    use Instr::*;
    matches!(
        instr,
        Lui { .. }
            | Auipc { .. }
            | Jal { .. }
            | Jalr { .. }
            | Beq { .. }
            | Bne { .. }
            | Blt { .. }
            | Bge { .. }
            | Bltu { .. }
            | Bgeu { .. }
            | Lb { .. }
            | Lh { .. }
            | Lw { .. }
            | Ld { .. }
            | Lbu { .. }
            | Lhu { .. }
            | Lwu { .. }
            | Sb { .. }
            | Sh { .. }
            | Sw { .. }
            | Sd { .. }
            | Addi { .. }
            | Slti { .. }
            | Sltiu { .. }
            | Xori { .. }
            | Ori { .. }
            | Andi { .. }
            | Slli { .. }
            | Srli { .. }
            | Srai { .. }
            | Add { .. }
            | Sub { .. }
            | Sll { .. }
            | Slt { .. }
            | Sltu { .. }
            | Xor { .. }
            | Srl { .. }
            | Sra { .. }
            | Or { .. }
            | And { .. }
            | Addiw { .. }
            | Slliw { .. }
            | Srliw { .. }
            | Sraiw { .. }
            | Addw { .. }
            | Subw { .. }
            | Sllw { .. }
            | Srlw { .. }
            | Sraw { .. }
            // ── M extension (E4-T13) ──
            | Mul { .. }
            | Mulh { .. }
            | Mulhsu { .. }
            | Mulhu { .. }
            | Div { .. }
            | Divu { .. }
            | Rem { .. }
            | Remu { .. }
            | Mulw { .. }
            | Divw { .. }
            | Divuw { .. }
            | Remw { .. }
            | Remuw { .. }
            // ── A extension (E4-T14) ──
            | LrW { .. }
            | LrD { .. }
            | ScW { .. }
            | ScD { .. }
            | AmoW { .. }
            | AmoD { .. }
            | Ecall
            | Ebreak
            | Fence { .. }
            | FenceI
    ) || fp_ext::is_fp_family(instr)
}

/// Every translated op that requires `mstatus.FS != Off`: all of F/D plus the inline
/// `fflags`/`frm`/`fcsr` accesses.
fn is_fp(instr: &Instr) -> bool {
    fp_ext::is_fp_family(instr)
}

/// FS cannot change inside a translated block (CSR writes terminate interpretation),
/// so check immediately before its first FP op. Never skip the integer prefix.
fn emit_fp_guard(f: &mut FuncBuilder, regs: &Regs, abi: &Abi, pc: u64, raw: u32, retired: u64) {
    f.local_get(STATE_BASE);
    f.i64_load(ALIGN8, abi.fp_state);
    f.i64_const(wasm_vm_core::jit::abi::FP_ENABLED as i64);
    f.i64_and();
    f.i64_eqz();
    f.if_(BlockType::Empty);
    emit_fp_illegal_exit(f, regs, abi, pc, raw, retired);
    f.end();
}

fn emit_fp_illegal_exit(
    f: &mut FuncBuilder,
    regs: &Regs,
    abi: &Abi,
    pc: u64,
    raw: u32,
    retired: u64,
) {
    writeback(f, regs, abi);
    write_pc_const(f, regs, abi, pc);
    record_chain_retired(f, regs, abi, retired);
    write_info_const(f, abi, i64::from(raw));
    write_reason(f, abi, ExitCode::IllegalInstruction);
    f.i32_const(ExitCode::IllegalInstruction as i32);
    f.return_();
}

fn push_rounding_mode(f: &mut FuncBuilder, abi: &Abi, rm: u8) {
    if rm == 7 {
        f.local_get(STATE_BASE);
        f.i64_load(ALIGN8, abi.fp_state);
        f.i64_const(5);
        f.i64_shr_u();
        f.i32_wrap_i64();
        f.i32_const(7);
        f.i32_and();
    } else {
        f.i32_const(i32::from(rm));
    }
}

/// Both pure helpers leave a packed result/flags word on the stack. Publish
/// the boxed FPR and sticky flags immediately so every later exit observes it.
fn emit_fp_packed_result(f: &mut FuncBuilder, abi: &Abi, rd: u8) {
    let packed = f.local(ValType::I64);
    f.local_tee(packed);
    box_f32(f);
    set_freg(f, abi, rd);
    f.local_get(STATE_BASE);
    f.local_get(STATE_BASE);
    f.i64_load(ALIGN8, abi.fp_state);
    f.local_get(packed);
    f.i64_const(32);
    f.i64_shr_u();
    f.i64_const(31);
    f.i64_and();
    f.i64_or();
    f.i64_store(ALIGN8, abi.fp_state);
}

fn push_freg(f: &mut FuncBuilder, abi: &Abi, register: u8) {
    f.local_get(STATE_BASE);
    f.i64_load(ALIGN8, abi.freg_base + u32::from(register) * 8);
}

/// Operand check only. Raw transfers deliberately bypass NaN-box canonicalization.
fn push_boxed_f32(f: &mut FuncBuilder, abi: &Abi, register: u8) {
    let raw = f.local(ValType::I64);
    push_freg(f, abi, register);
    f.local_tee(raw);
    f.i64_const(32);
    f.i64_shr_u();
    f.i64_const(0xffff_ffff);
    f.i64_eq();
    f.if_(BlockType::Value(ValType::I64));
    f.local_get(raw);
    f.else_();
    f.i64_const(0x7fc0_0000);
    f.end();
}

fn box_f32(f: &mut FuncBuilder) {
    f.i64_const(0xffff_ffff);
    f.i64_and();
    f.i64_const(0xffff_ffff_0000_0000_u64 as i64);
    f.i64_or();
}

/// FPR writes are immediately visible to successors and precise fault exits.
/// No FP locals survive across a call; the mask records only executed writes.
fn set_freg(f: &mut FuncBuilder, abi: &Abi, register: u8) {
    let result = f.local(ValType::I64);
    f.local_set(result);
    f.local_get(STATE_BASE);
    f.local_get(result);
    f.i64_store(ALIGN8, abi.freg_base + u32::from(register) * 8);
    f.local_get(STATE_BASE);
    f.local_get(STATE_BASE);
    f.i64_load(ALIGN8, abi.fp_state);
    f.i64_const(((1_u64 << (32 + u32::from(register))) | wasm_vm_core::jit::abi::FP_DIRTY) as i64);
    f.i64_or();
    f.i64_store(ALIGN8, abi.fp_state);
}

/// IEEE single-precision comparisons using only integer bit operations. NaN
/// boxes are checked before classifying the operands. Signed zeros compare
/// equal; negative finite values reverse the unsigned bit-pattern ordering.
fn emit_fp_compare(
    f: &mut FuncBuilder,
    regs: &mut Regs,
    abi: &Abi,
    op: wasm_vm_core::decode::FpCmpOp,
    rd: u8,
    rs1: u8,
    rs2: u8,
) {
    use wasm_vm_core::decode::FpCmpOp;
    let a = f.local(ValType::I32);
    let b = f.local(ValType::I32);
    let nan_a = f.local(ValType::I32);
    let nan_b = f.local(ValType::I32);
    let invalid = f.local(ValType::I32);
    for (register, bits, nan) in [(rs1, a, nan_a), (rs2, b, nan_b)] {
        push_boxed_f32(f, abi, register);
        f.i32_wrap_i64();
        f.local_tee(bits);
        f.i32_const(0x7fff_ffff);
        f.i32_and();
        f.i32_const(0x7f80_0000);
        f.i32_gt_u();
        f.local_set(nan);
    }
    f.local_get(nan_a);
    f.local_get(nan_b);
    f.i32_or();
    f.if_(BlockType::Value(ValType::I32));
    if op == FpCmpOp::Eq {
        // Quiet equality raises NV only for a signaling NaN. A malformed box
        // has already become canonical quiet NaN, regardless of its low bits.
        for (bits, nan) in [(a, nan_a), (b, nan_b)] {
            f.local_get(nan);
            f.local_get(bits);
            f.i32_const(0x0040_0000);
            f.i32_and();
            f.i32_eqz();
            f.i32_and();
        }
        f.i32_or();
    } else {
        f.i32_const(1);
    }
    f.local_set(invalid);
    f.i32_const(0); // Every comparison with NaN is false.
    f.else_();
    f.local_get(a);
    f.local_get(b);
    f.i32_eq();
    f.local_get(a);
    f.local_get(b);
    f.i32_or();
    f.i32_const(0x7fff_ffff);
    f.i32_and();
    f.i32_eqz();
    f.i32_or(); // Same encoding or either signed-zero pair.
    if op != FpCmpOp::Eq {
        f.if_(BlockType::Value(ValType::I32));
        f.i32_const(if op == FpCmpOp::Le { 1 } else { 0 });
        f.else_();
        f.local_get(a);
        f.local_get(b);
        f.i32_xor();
        f.i32_const(0);
        f.i32_lt_s();
        f.if_(BlockType::Value(ValType::I32));
        f.local_get(a);
        f.i32_const(0);
        f.i32_lt_s(); // Opposite signs: negative operand is smaller.
        f.else_();
        f.local_get(a);
        f.i32_const(0);
        f.i32_lt_s();
        f.if_(BlockType::Value(ValType::I32));
        f.local_get(a);
        f.local_get(b);
        f.i32_gt_u(); // Same negative sign: larger magnitude is smaller.
        f.else_();
        f.local_get(a);
        f.local_get(b);
        f.i32_lt_u();
        f.end();
        f.end();
        f.end();
    }
    f.end();
    f.i64_extend_i32_u();
    set_reg(f, regs, rd);

    // Comparisons dirty FP control state even with x0 as destination. Accrue
    // flags immediately in the shared handoff so successors and fault exits
    // retain them without writing any FPR or changing frm.
    f.local_get(STATE_BASE);
    f.local_get(STATE_BASE);
    f.i64_load(ALIGN8, abi.fp_state);
    f.i64_const(wasm_vm_core::jit::abi::FP_DIRTY as i64);
    f.i64_or();
    f.local_get(invalid);
    f.i64_extend_i32_u();
    f.i64_const(4);
    f.i64_shl();
    f.i64_or();
    f.i64_store(ALIGN8, abi.fp_state);
}

/// Atomic memory operations are the only translated operations that consume reservation state
/// owned by the host. A pending raw-store log must be committed before any of these execute.
fn is_atomic(instr: &Instr) -> bool {
    use Instr::*;
    matches!(
        instr,
        LrW { .. } | LrD { .. } | ScW { .. } | ScD { .. } | AmoW { .. } | AmoD { .. }
    )
}

// ── register materialization ────────────────────────────────────────────────

/// Push guest register `r`'s live value onto the WASM stack as an `i64`. `x0` folds to a constant 0;
/// any other register is lazily loaded from `state_base + 8*r` into its local on first use.
fn push_reg(f: &mut FuncBuilder, regs: &mut Regs, abi: &Abi, r: u8) {
    if r == 0 {
        f.i64_const(0);
        return;
    }
    if let Some(globals) = regs.globals {
        f.global_get(globals[r as usize]);
        return;
    }
    let local = match regs.local[r as usize] {
        Some(l) => l,
        None => {
            let l = f.local(ValType::I64);
            f.local_get(STATE_BASE);
            f.i64_load(ALIGN8, abi.xreg_base + u32::from(r) * 8);
            f.local_set(l);
            regs.local[r as usize] = Some(l);
            l
        }
    };
    f.local_get(local);
}

/// Push guest register `r` truncated to its low 32 bits (`i32`) — the operand form for `*W` ops.
fn push_reg_i32(f: &mut FuncBuilder, regs: &mut Regs, abi: &Abi, r: u8) {
    push_reg(f, regs, abi, r);
    f.i32_wrap_i64();
}

/// Consume the `i64` on top of the stack as the new value of guest register `rd`. Writes to `x0`
/// are discarded (the value is dropped); otherwise the register's local is set and marked dirty.
fn set_reg(f: &mut FuncBuilder, regs: &mut Regs, rd: u8) {
    if rd == 0 {
        f.drop();
        return;
    }
    if let Some(globals) = regs.globals {
        f.global_set(globals[rd as usize]);
        return;
    }
    let local = match regs.local[rd as usize] {
        Some(l) => l,
        None => {
            // Written before ever read: allocate a local but emit no load (fully overwritten).
            let l = f.local(ValType::I64);
            regs.local[rd as usize] = Some(l);
            l
        }
    };
    f.local_set(local);
    regs.dirty[rd as usize] = true;
}

/// Write every dirty register back to the `x[]` array in linear memory. Called at every exit point,
/// before the block returns (the eager-writeback discipline). `x0` is never written back.
fn writeback(f: &mut FuncBuilder, regs: &Regs, abi: &Abi) {
    if let Some(globals) = regs.globals {
        for r in 1..32u8 {
            if regs.writeback_mask & (1_u32 << u32::from(r)) != 0 {
                // The batch-level writeback mask says which registers can be written anywhere in
                // the module; the live dirty mask narrows that to the functions that actually ran
                // on this chain. This keeps the precise import/cross-module state boundary while
                // avoiding a 31-word sweep for a one-register short block.
                f.global_get(regs.dirty_global.expect("direct globals include dirty"));
                f.i32_const(1_i32 << u32::from(r));
                f.i32_and();
                f.if_(BlockType::Empty);
                f.local_get(STATE_BASE);
                f.global_get(globals[r as usize]);
                f.i64_store(ALIGN8, abi.xreg_base + u32::from(r) * 8);
                f.end();
            }
        }
        let dirty = regs.dirty_global.expect("direct globals include dirty");
        f.local_get(STATE_BASE);
        f.global_get(dirty);
        f.i32_store(0, abi.chain_reg_dirty);
        emit_chain_state_writeback(f, regs, abi);
        return;
    }
    for r in 1..32u8 {
        if regs.dirty[r as usize] {
            let l = regs.local[r as usize].expect("dirty register must have a local");
            f.local_get(STATE_BASE);
            f.local_get(l);
            f.i64_store(ALIGN8, abi.xreg_base + u32::from(r) * 8);
        }
    }
}

fn write_pc_const(f: &mut FuncBuilder, regs: &Regs, abi: &Abi, pc: u64) {
    f.local_get(STATE_BASE);
    push_pc_rel(f, regs, pc); // E4-T16: virtual PC = entry_pc + (pc - base_pc)
    f.i64_store(ALIGN8, abi.exit_pc);
}

fn write_pc_local(f: &mut FuncBuilder, abi: &Abi, local: u32) {
    f.local_get(STATE_BASE);
    f.local_get(local);
    f.i64_store(ALIGN8, abi.exit_pc);
}

fn write_reason(f: &mut FuncBuilder, abi: &Abi, code: ExitCode) {
    f.local_get(STATE_BASE);
    f.i64_const(code as i64);
    f.i64_store(ALIGN8, abi.exit_reason);
}

fn write_info_const(f: &mut FuncBuilder, abi: &Abi, v: i64) {
    f.local_get(STATE_BASE);
    f.i64_const(v);
    f.i64_store(ALIGN8, abi.exit_info);
}

// ── ALU / load / store (non-terminator) lowering ────────────────────────────

fn emit_alu(
    f: &mut FuncBuilder,
    regs: &mut Regs,
    abi: &Abi,
    instr: Instr,
    pc: u64,
    fp_imports: FpHelperImports,
    retired_before: u64,
) {
    use Instr::*;
    if fp_ext::handles(&instr) {
        fp_ext::emit(f, regs, abi, instr, fp_imports);
        return;
    }
    match instr {
        FsgnjS { op, rd, rs1, rs2 } => {
            use wasm_vm_core::decode::FpSgnjOp;
            let a = f.local(ValType::I64);
            push_boxed_f32(f, abi, rs1);
            f.local_set(a);
            f.local_get(a);
            f.i64_const(0x7fff_ffff);
            f.i64_and();
            push_boxed_f32(f, abi, rs2);
            match op {
                FpSgnjOp::J => {}
                FpSgnjOp::Jn => {
                    f.i64_const(-1);
                    f.i64_xor();
                }
                FpSgnjOp::Jx => {
                    f.local_get(a);
                    f.i64_xor();
                }
            }
            f.i64_const(0x8000_0000);
            f.i64_and();
            f.i64_or();
            box_f32(f);
            set_freg(f, abi, rd);
        }
        FmvWX { rd, rs1 } => {
            push_reg(f, regs, abi, rs1);
            box_f32(f);
            set_freg(f, abi, rd);
        }
        FmvXW { rd, rs1 } => {
            push_freg(f, abi, rs1);
            f.i32_wrap_i64();
            f.i64_extend_i32_s();
            set_reg(f, regs, rd);
        }
        FpCmpS { op, rd, rs1, rs2 } => emit_fp_compare(f, regs, abi, op, rd, rs1, rs2),
        FpFusedS {
            op: FpFusedOp::Madd,
            rd,
            rs1,
            rs2,
            rs3,
            rm,
        } => {
            // Load/canonicalize every source before publishing the destination,
            // including when rd aliases any of the three operands.
            for source in [rs1, rs2, rs3] {
                push_boxed_f32(f, abi, source);
                f.i32_wrap_i64();
            }
            push_rounding_mode(f, abi, rm);
            f.call(
                fp_imports
                    .fmadd
                    .expect("selected FMADD.S imports its helper"),
            );
            emit_fp_packed_result(f, abi, rd);
        }
        FpArithS {
            op,
            rd,
            rs1,
            rs2,
            rm,
        } => {
            // FS and resolved rm have been checked at this exact guest PC.
            // The helper sees only boxed operand bits and returns result/flags.
            push_boxed_f32(f, abi, rs1);
            f.i32_wrap_i64();
            push_boxed_f32(f, abi, rs2);
            f.i32_wrap_i64();
            if op == FpArithOp::Div {
                push_rounding_mode(f, abi, rm);
                f.call(
                    fp_imports
                        .division
                        .expect("selected division imports its helper"),
                );
            } else {
                f.i32_const(i32::from(op == FpArithOp::Mul));
                push_rounding_mode(f, abi, rm);
                f.call(FP_ARITH_IMPORT);
            }
            emit_fp_packed_result(f, abi, rd);
        }
        FcvtFromIntS { width, rd, rs1, rm } => {
            push_reg(f, regs, abi, rs1);
            f.i32_const(match width {
                FpIntWidth::W => 0,
                FpIntWidth::Wu => 1,
                FpIntWidth::L => 2,
                FpIntWidth::Lu => 3,
            });
            push_rounding_mode(f, abi, rm);
            f.call(
                fp_imports
                    .from_int
                    .expect("selected conversion imports its helper"),
            );
            emit_fp_packed_result(f, abi, rd);
        }
        FcvtToIntS { width, rd, rs1, rm } => {
            let packed = f.local(ValType::I64);
            push_boxed_f32(f, abi, rs1);
            f.i32_wrap_i64();
            f.i32_const(i32::from(width == FpIntWidth::Wu));
            push_rounding_mode(f, abi, rm);
            f.call(
                fp_imports
                    .to_word
                    .expect("selected conversion imports its helper"),
            );
            f.local_tee(packed);
            f.i32_wrap_i64();
            f.i64_extend_i32_s();
            set_reg(f, regs, rd);
            // Conversion updates fcsr/FS even when its exact result goes to x0.
            // No FPR write or FPR dirty-mask bit is produced by this operation.
            f.local_get(STATE_BASE);
            f.local_get(STATE_BASE);
            f.i64_load(ALIGN8, abi.fp_state);
            f.local_get(packed);
            f.i64_const(32);
            f.i64_shr_u();
            f.i64_const(31);
            f.i64_and();
            f.i64_or();
            f.i64_const(wasm_vm_core::jit::abi::FP_DIRTY as i64);
            f.i64_or();
            f.i64_store(ALIGN8, abi.fp_state);
        }
        // ── U-type ──
        Lui { rd, imm } => {
            f.i64_const(imm);
            set_reg(f, regs, rd);
        }
        Auipc { rd, imm } => {
            // E4-T16: auipc is PC-relative → virtual entry_pc + (pc + imm - base_pc).
            push_pc_rel(f, regs, pc.wrapping_add(imm as u64));
            set_reg(f, regs, rd);
        }
        // ── OP-IMM ──
        Addi { rd, rs1, imm } => {
            push_reg(f, regs, abi, rs1);
            f.i64_const(imm);
            f.i64_add();
            set_reg(f, regs, rd);
        }
        Slti { rd, rs1, imm } => {
            push_reg(f, regs, abi, rs1);
            f.i64_const(imm);
            f.i64_lt_s();
            f.i64_extend_i32_u();
            set_reg(f, regs, rd);
        }
        Sltiu { rd, rs1, imm } => {
            push_reg(f, regs, abi, rs1);
            f.i64_const(imm); // `imm as u64` — same bit pattern; i64.lt_u is a 64-bit unsigned cmp
            f.i64_lt_u();
            f.i64_extend_i32_u();
            set_reg(f, regs, rd);
        }
        Xori { rd, rs1, imm } => {
            push_reg(f, regs, abi, rs1);
            f.i64_const(imm);
            f.i64_xor();
            set_reg(f, regs, rd);
        }
        Ori { rd, rs1, imm } => {
            push_reg(f, regs, abi, rs1);
            f.i64_const(imm);
            f.i64_or();
            set_reg(f, regs, rd);
        }
        Andi { rd, rs1, imm } => {
            push_reg(f, regs, abi, rs1);
            f.i64_const(imm);
            f.i64_and();
            set_reg(f, regs, rd);
        }
        Slli { rd, rs1, shamt } => {
            push_reg(f, regs, abi, rs1);
            f.i64_const(i64::from(shamt));
            f.i64_shl();
            set_reg(f, regs, rd);
        }
        Srli { rd, rs1, shamt } => {
            push_reg(f, regs, abi, rs1);
            f.i64_const(i64::from(shamt));
            f.i64_shr_u();
            set_reg(f, regs, rd);
        }
        Srai { rd, rs1, shamt } => {
            push_reg(f, regs, abi, rs1);
            f.i64_const(i64::from(shamt));
            f.i64_shr_s();
            set_reg(f, regs, rd);
        }
        // ── OP-IMM-32 (*W) ──
        Addiw { rd, rs1, imm } => {
            push_reg(f, regs, abi, rs1);
            f.i64_const(imm);
            f.i64_add();
            f.i32_wrap_i64();
            f.i64_extend_i32_s();
            set_reg(f, regs, rd);
        }
        Slliw { rd, rs1, shamt } => {
            push_reg_i32(f, regs, abi, rs1);
            f.i32_const(i32::from(shamt));
            f.i32_shl();
            f.i64_extend_i32_s();
            set_reg(f, regs, rd);
        }
        Srliw { rd, rs1, shamt } => {
            push_reg_i32(f, regs, abi, rs1);
            f.i32_const(i32::from(shamt));
            f.i32_shr_u();
            f.i64_extend_i32_s();
            set_reg(f, regs, rd);
        }
        Sraiw { rd, rs1, shamt } => {
            push_reg_i32(f, regs, abi, rs1);
            f.i32_const(i32::from(shamt));
            f.i32_shr_s();
            f.i64_extend_i32_s();
            set_reg(f, regs, rd);
        }
        // ── OP (R-type) ──
        Add { rd, rs1, rs2 } => {
            push_reg(f, regs, abi, rs1);
            push_reg(f, regs, abi, rs2);
            f.i64_add();
            set_reg(f, regs, rd);
        }
        Sub { rd, rs1, rs2 } => {
            push_reg(f, regs, abi, rs1);
            push_reg(f, regs, abi, rs2);
            f.i64_sub();
            set_reg(f, regs, rd);
        }
        // RV64 register shifts use rs2[5:0]; i64.shl/shr already mask the count mod 64.
        Sll { rd, rs1, rs2 } => {
            push_reg(f, regs, abi, rs1);
            push_reg(f, regs, abi, rs2);
            f.i64_shl();
            set_reg(f, regs, rd);
        }
        Srl { rd, rs1, rs2 } => {
            push_reg(f, regs, abi, rs1);
            push_reg(f, regs, abi, rs2);
            f.i64_shr_u();
            set_reg(f, regs, rd);
        }
        Sra { rd, rs1, rs2 } => {
            push_reg(f, regs, abi, rs1);
            push_reg(f, regs, abi, rs2);
            f.i64_shr_s();
            set_reg(f, regs, rd);
        }
        Slt { rd, rs1, rs2 } => {
            push_reg(f, regs, abi, rs1);
            push_reg(f, regs, abi, rs2);
            f.i64_lt_s();
            f.i64_extend_i32_u();
            set_reg(f, regs, rd);
        }
        Sltu { rd, rs1, rs2 } => {
            push_reg(f, regs, abi, rs1);
            push_reg(f, regs, abi, rs2);
            f.i64_lt_u();
            f.i64_extend_i32_u();
            set_reg(f, regs, rd);
        }
        Xor { rd, rs1, rs2 } => {
            push_reg(f, regs, abi, rs1);
            push_reg(f, regs, abi, rs2);
            f.i64_xor();
            set_reg(f, regs, rd);
        }
        Or { rd, rs1, rs2 } => {
            push_reg(f, regs, abi, rs1);
            push_reg(f, regs, abi, rs2);
            f.i64_or();
            set_reg(f, regs, rd);
        }
        And { rd, rs1, rs2 } => {
            push_reg(f, regs, abi, rs1);
            push_reg(f, regs, abi, rs2);
            f.i64_and();
            set_reg(f, regs, rd);
        }
        // ── OP-32 (*W), rs2[4:0] shift, 32-bit compute then sign-extend ──
        Addw { rd, rs1, rs2 } => {
            push_reg_i32(f, regs, abi, rs1);
            push_reg_i32(f, regs, abi, rs2);
            f.i32_add();
            f.i64_extend_i32_s();
            set_reg(f, regs, rd);
        }
        Subw { rd, rs1, rs2 } => {
            push_reg_i32(f, regs, abi, rs1);
            push_reg_i32(f, regs, abi, rs2);
            f.i32_sub();
            f.i64_extend_i32_s();
            set_reg(f, regs, rd);
        }
        Sllw { rd, rs1, rs2 } => {
            push_reg_i32(f, regs, abi, rs1);
            push_reg_i32(f, regs, abi, rs2); // i32.shl masks count mod 32 == rs2 & 0x1F
            f.i32_shl();
            f.i64_extend_i32_s();
            set_reg(f, regs, rd);
        }
        Srlw { rd, rs1, rs2 } => {
            push_reg_i32(f, regs, abi, rs1);
            push_reg_i32(f, regs, abi, rs2);
            f.i32_shr_u();
            f.i64_extend_i32_s();
            set_reg(f, regs, rd);
        }
        Sraw { rd, rs1, rs2 } => {
            if mutation_is(mut_hooks::SHIFT_MASK_WRONG) {
                // BUG (E4-T25 injected): 64-bit arithmetic shift of the full rs1 by rs2 mod 64,
                // instead of the *W form (i32 rs1, mask mod 32, then sign-extend).
                push_reg(f, regs, abi, rs1);
                push_reg(f, regs, abi, rs2);
                f.i64_shr_s();
                set_reg(f, regs, rd);
            } else {
                push_reg_i32(f, regs, abi, rs1);
                push_reg_i32(f, regs, abi, rs2);
                f.i32_shr_s();
                f.i64_extend_i32_s();
                set_reg(f, regs, rd);
            }
        }
        // ── loads (side-exit to env.load) ──
        Lb { rd, rs1, imm } => emit_load(
            f,
            regs,
            abi,
            rd,
            rs1,
            imm,
            load_kind::LB,
            pc,
            retired_before,
        ),
        Lh { rd, rs1, imm } => emit_load(
            f,
            regs,
            abi,
            rd,
            rs1,
            imm,
            load_kind::LH,
            pc,
            retired_before,
        ),
        Lw { rd, rs1, imm } => {
            // BUG (E4-T25 injected): lower LW with the zero-extending LWU kind (dropped sign-ext).
            let kind = if mutation_is(mut_hooks::LW_DROP_SEXT) {
                load_kind::LWU
            } else {
                load_kind::LW
            };
            emit_load(f, regs, abi, rd, rs1, imm, kind, pc, retired_before)
        }
        Ld { rd, rs1, imm } => emit_load(
            f,
            regs,
            abi,
            rd,
            rs1,
            imm,
            load_kind::LD,
            pc,
            retired_before,
        ),
        Lbu { rd, rs1, imm } => emit_load(
            f,
            regs,
            abi,
            rd,
            rs1,
            imm,
            load_kind::LBU,
            pc,
            retired_before,
        ),
        Lhu { rd, rs1, imm } => emit_load(
            f,
            regs,
            abi,
            rd,
            rs1,
            imm,
            load_kind::LHU,
            pc,
            retired_before,
        ),
        Lwu { rd, rs1, imm } => emit_load(
            f,
            regs,
            abi,
            rd,
            rs1,
            imm,
            load_kind::LWU,
            pc,
            retired_before,
        ),
        Flw { rd, rs1, imm } => {
            emit_load_value(f, regs, abi, rs1, imm, load_kind::LWU, pc, retired_before);
            box_f32(f);
            set_freg(f, abi, rd);
        }
        Fld { rd, rs1, imm } => {
            emit_load_value(f, regs, abi, rs1, imm, load_kind::LD, pc, retired_before);
            set_freg(f, abi, rd);
        }
        // ── stores (same checked path for both register banks) ──
        Sb { rs1, rs2, imm } => emit_store(
            f,
            regs,
            abi,
            rs1,
            StoreSource::Integer(rs2),
            imm,
            1,
            pc,
            retired_before,
        ),
        Sh { rs1, rs2, imm } => emit_store(
            f,
            regs,
            abi,
            rs1,
            StoreSource::Integer(rs2),
            imm,
            2,
            pc,
            retired_before,
        ),
        Sw { rs1, rs2, imm } => emit_store(
            f,
            regs,
            abi,
            rs1,
            StoreSource::Integer(rs2),
            imm,
            4,
            pc,
            retired_before,
        ),
        Sd { rs1, rs2, imm } => emit_store(
            f,
            regs,
            abi,
            rs1,
            StoreSource::Integer(rs2),
            imm,
            8,
            pc,
            retired_before,
        ),
        Fsw { rs1, rs2, imm } => emit_store(
            f,
            regs,
            abi,
            rs1,
            StoreSource::Float(rs2),
            imm,
            4,
            pc,
            retired_before,
        ),
        Fsd { rs1, rs2, imm } => emit_store(
            f,
            regs,
            abi,
            rs1,
            StoreSource::Float(rs2),
            imm,
            8,
            pc,
            retired_before,
        ),
        // ── M extension: multiply (E4-T13) ──
        Mul { rd, rs1, rs2 } => {
            // Low 64 bits of the product; signedness is irrelevant for the low half.
            push_reg(f, regs, abi, rs1);
            push_reg(f, regs, abi, rs2);
            f.i64_mul();
            set_reg(f, regs, rd);
        }
        Mulh { rd, rs1, rs2 } => emit_mulh(f, regs, abi, rd, rs1, rs2, MulhKind::Ss),
        Mulhsu { rd, rs1, rs2 } => emit_mulh(f, regs, abi, rd, rs1, rs2, MulhKind::Su),
        Mulhu { rd, rs1, rs2 } => emit_mulh(f, regs, abi, rd, rs1, rs2, MulhKind::Uu),
        Mulw { rd, rs1, rs2 } => {
            // Low 32 bits of the product, then sign-extend to 64.
            push_reg_i32(f, regs, abi, rs1);
            push_reg_i32(f, regs, abi, rs2);
            f.i32_mul();
            f.i64_extend_i32_s();
            set_reg(f, regs, rd);
        }
        // ── M extension: divide / remainder (E4-T13) ──
        Div { rd, rs1, rs2 } => emit_div_rem64(f, regs, abi, rd, rs1, rs2, DivKind::Div),
        Divu { rd, rs1, rs2 } => emit_div_rem64(f, regs, abi, rd, rs1, rs2, DivKind::Divu),
        Rem { rd, rs1, rs2 } => emit_div_rem64(f, regs, abi, rd, rs1, rs2, DivKind::Rem),
        Remu { rd, rs1, rs2 } => emit_div_rem64(f, regs, abi, rd, rs1, rs2, DivKind::Remu),
        Divw { rd, rs1, rs2 } => emit_div_rem32(f, regs, abi, rd, rs1, rs2, DivKind::Div),
        Divuw { rd, rs1, rs2 } => emit_div_rem32(f, regs, abi, rd, rs1, rs2, DivKind::Divu),
        Remw { rd, rs1, rs2 } => emit_div_rem32(f, regs, abi, rd, rs1, rs2, DivKind::Rem),
        Remuw { rd, rs1, rs2 } => emit_div_rem32(f, regs, abi, rd, rs1, rs2, DivKind::Remu),
        // ── A extension (E4-T14): route to the runtime imports (interpreter's own atomic code) ──
        LrW { rd, rs1, .. } => {
            emit_pending_store_atomic_barrier(f, regs, abi, pc, retired_before);
            emit_lr(f, regs, abi, rd, rs1, 4, pc, retired_before)
        }
        LrD { rd, rs1, .. } => {
            emit_pending_store_atomic_barrier(f, regs, abi, pc, retired_before);
            emit_lr(f, regs, abi, rd, rs1, 8, pc, retired_before)
        }
        ScW { rd, rs1, rs2, .. } => {
            emit_pending_store_atomic_barrier(f, regs, abi, pc, retired_before);
            emit_sc(f, regs, abi, rd, rs1, rs2, 4, pc, retired_before)
        }
        ScD { rd, rs1, rs2, .. } => {
            emit_pending_store_atomic_barrier(f, regs, abi, pc, retired_before);
            emit_sc(f, regs, abi, rd, rs1, rs2, 8, pc, retired_before)
        }
        AmoW {
            op, rd, rs1, rs2, ..
        } => {
            emit_pending_store_atomic_barrier(f, regs, abi, pc, retired_before);
            emit_amo(
                f,
                regs,
                abi,
                rd,
                rs1,
                rs2,
                amo_op_code(op),
                4,
                pc,
                retired_before,
            )
        }
        AmoD {
            op, rd, rs1, rs2, ..
        } => {
            emit_pending_store_atomic_barrier(f, regs, abi, pc, retired_before);
            emit_amo(
                f,
                regs,
                abi,
                rd,
                rs1,
                rs2,
                amo_op_code(op),
                8,
                pc,
                retired_before,
            )
        }
        // FENCE retires as a no-op mid-block only if it were non-terminating; but FENCE/FENCE.I are
        // terminators handled elsewhere. Anything else was rejected by `supported`.
        _ => unreachable!("emit_alu called on a non-RV64I / terminator op"),
    }
}

/// `rd = extend(mem[rs1 + imm])`. Registers are written back AND the faulting-instruction PC is
/// materialized into `exit_pc` before any access (the "materialize before a potentially-trapping
/// op" rule, `docs/jit-architecture.md` §4). So if the access faults, the runtime sees the precise
/// register file (as of the prior instruction) plus `exit_pc = pc` (→ `mepc`), and delivers the
/// trap without re-interpreting the block from entry (which would replay any earlier side-effect).
/// Dispatches on the memory model: always-call-out (E4-T09) or the inline-TLB fast path (E4-T11).
#[allow(clippy::too_many_arguments)]
fn emit_load(
    f: &mut FuncBuilder,
    regs: &mut Regs,
    abi: &Abi,
    rd: u8,
    rs1: u8,
    imm: i64,
    kind: i32,
    pc: u64,
    retired_before: u64,
) {
    emit_load_value(f, regs, abi, rs1, imm, kind, pc, retired_before);
    set_reg(f, regs, rd);
}

/// Leave the successfully loaded bits on the stack. The destination is written
/// only after the access returns, so a fault cannot dirty FS or overwrite an FPR.
#[allow(clippy::too_many_arguments)]
fn emit_load_value(
    f: &mut FuncBuilder,
    regs: &mut Regs,
    abi: &Abi,
    rs1: u8,
    imm: i64,
    kind: i32,
    pc: u64,
    retired_before: u64,
) {
    match abi.mem {
        MemModel::SoftmmuImports => {
            writeback(f, regs, abi);
            write_pc_const(f, regs, abi, pc);
            record_chain_retired(f, regs, abi, retired_before);
            // effective address = rs1 + imm (wrapping u64)
            push_reg(f, regs, abi, rs1);
            f.i64_const(imm);
            f.i64_add();
            f.i32_const(kind);
            f.call(LOAD_IMPORT);
        }
        MemModel::InlineTlb | MemModel::InlineTlbLoads => {
            emit_load_tlb(f, regs, abi, rs1, imm, kind, pc, retired_before)
        }
    }
}

#[derive(Clone, Copy)]
enum StoreSource {
    Integer(u8),
    Float(u8),
}

fn push_store_source(f: &mut FuncBuilder, regs: &mut Regs, abi: &Abi, source: StoreSource) {
    match source {
        StoreSource::Integer(register) => push_reg(f, regs, abi, register),
        // Stores transfer raw bits, including malformed boxes and NaN payloads.
        StoreSource::Float(register) => push_freg(f, abi, register),
    }
}

/// `mem[rs1 + imm] = rs2` (low `width` bytes). Same precise-state discipline as [`emit_load`]:
/// writeback + `exit_pc = pc` before the access, so a fault side-exits precisely and any earlier
/// committing store (e.g. an MMIO write) is never re-executed.
#[allow(clippy::too_many_arguments)]
fn emit_store(
    f: &mut FuncBuilder,
    regs: &mut Regs,
    abi: &Abi,
    rs1: u8,
    source: StoreSource,
    imm: i64,
    width: i32,
    pc: u64,
    retired_before: u64,
) {
    match abi.mem {
        MemModel::SoftmmuImports | MemModel::InlineTlbLoads => {
            writeback(f, regs, abi);
            write_pc_const(f, regs, abi, pc);
            record_chain_retired(f, regs, abi, retired_before);
            push_reg(f, regs, abi, rs1);
            f.i64_const(imm);
            f.i64_add();
            push_store_source(f, regs, abi, source);
            f.i32_const(width);
            f.call(STORE_IMPORT);
        }
        MemModel::InlineTlb => {
            emit_store_tlb(f, regs, abi, rs1, source, imm, width, pc, retired_before)
        }
    }
}

// ── A extension (E4-T14): LR / SC / AMO via runtime imports ─────────────────
//
// All three route to a host import that calls the interpreter's OWN atomic + reservation code, so
// the memory effect, the returned value, AND the shared `resv` state are byte-identical to the
// interpreter — which is what makes an interpreter/JIT tier switch mid-LR/SC coherent. The address
// is `rs1` (the A extension has no offset immediate). Like loads/stores, each op can trap
// (misalignment / access fault), so it obeys the precise-state discipline: flush the dirty set and
// materialize `exit_pc = pc` BEFORE the call, so a fault side-exits precisely (no re-interpretation
// of the block from entry, which would replay any earlier committing store).

/// `rd = sext(LR.width(mem[rs1]))`, setting the reservation. → `env.lr(addr, width) -> i64`.
#[allow(clippy::too_many_arguments)]
fn emit_lr(
    f: &mut FuncBuilder,
    regs: &mut Regs,
    abi: &Abi,
    rd: u8,
    rs1: u8,
    width: i32,
    pc: u64,
    retired_before: u64,
) {
    writeback(f, regs, abi);
    write_pc_const(f, regs, abi, pc);
    record_chain_retired(f, regs, abi, retired_before);
    push_reg(f, regs, abi, rs1);
    f.i32_const(width);
    f.call(LR_IMPORT);
    set_reg(f, regs, rd);
}

/// `rd = SC.width(mem[rs1], rs2)` (0 success / 1 fail). → `env.sc(addr, val, width) -> i64`.
#[allow(clippy::too_many_arguments)]
fn emit_sc(
    f: &mut FuncBuilder,
    regs: &mut Regs,
    abi: &Abi,
    rd: u8,
    rs1: u8,
    rs2: u8,
    width: i32,
    pc: u64,
    retired_before: u64,
) {
    writeback(f, regs, abi);
    write_pc_const(f, regs, abi, pc);
    record_chain_retired(f, regs, abi, retired_before);
    push_reg(f, regs, abi, rs1);
    push_reg(f, regs, abi, rs2);
    f.i32_const(width);
    f.call(SC_IMPORT);
    set_reg(f, regs, rd);
}

/// `rd = sext(old); mem[rs1] = amo_op(old, rs2)`. → `env.amo(addr, val, op, width) -> i64`.
#[allow(clippy::too_many_arguments)]
fn emit_amo(
    f: &mut FuncBuilder,
    regs: &mut Regs,
    abi: &Abi,
    rd: u8,
    rs1: u8,
    rs2: u8,
    op: i32,
    width: i32,
    pc: u64,
    retired_before: u64,
) {
    writeback(f, regs, abi);
    write_pc_const(f, regs, abi, pc);
    record_chain_retired(f, regs, abi, retired_before);
    push_reg(f, regs, abi, rs1);
    push_reg(f, regs, abi, rs2);
    f.i32_const(op);
    f.i32_const(width);
    f.call(AMO_IMPORT);
    set_reg(f, regs, rd);
}

// ── E4-T11 inline direct-mapped TLB fast path ───────────────────────────────
//
// The load-`kind` codes double as the width (in bytes) + signedness selector. The width guards the
// natural-alignment test (an aligned access to a 4 KiB-divisible width can never straddle a page, so
// the single alignment check subsumes the straddle check); the raw wasm opcode does the extension.
fn load_kind_width(kind: i32) -> i64 {
    match kind {
        load_kind::LB | load_kind::LBU => 1,
        load_kind::LH | load_kind::LHU => 2,
        load_kind::LW | load_kind::LWU => 4,
        load_kind::LD => 8,
        _ => unreachable!("bad load kind"),
    }
}

/// Emit `eaddr = base + ((va >> 12) & (entries-1)) * SLOT` (an i32 linear address of the TLB slot for
/// `va`'s page) into local `eaddr`. `va_local` holds the effective address.
fn emit_slot_addr(f: &mut FuncBuilder, tlb: &TlbLayout, va_local: u32, base: u32, eaddr: u32) {
    f.local_get(va_local);
    f.i64_const(12);
    f.i64_shr_u();
    f.i64_const(i64::from(tlb.entries - 1));
    f.i64_and();
    f.i64_const(i64::from(TlbLayout::SLOT));
    f.i64_mul();
    f.i32_wrap_i64();
    f.i32_const(base as i32);
    f.i32_add();
    f.local_set(eaddr);
}

/// Push the i32 boolean `aligned(va,width) && slot.tag == want_tag(va)` — the fast-path-taken
/// predicate. `eaddr` must already hold the slot address.
fn emit_hit_predicate(f: &mut FuncBuilder, va_local: u32, eaddr: u32, width: i64) {
    // aligned: (va & (width-1)) == 0. Width 1 is always aligned.
    if width == 1 {
        f.i32_const(1);
    } else {
        f.local_get(va_local);
        f.i64_const(width - 1);
        f.i64_and();
        f.i64_eqz();
    }
    // tag match: slot.tag == (va & ~0xFFF) | VALID
    f.local_get(eaddr);
    f.i64_load(0, TlbLayout::TAG_OFF);
    f.local_get(va_local);
    f.i64_const(!0xFFF_i64);
    f.i64_and();
    f.i64_const(TlbLayout::VALID);
    f.i64_or();
    f.i64_eq();
    f.i32_and();
}

/// Push the i32 host linear address `wrap((va + slot.addend))` for a fast-path hit. `eaddr` holds the
/// slot address; the addend is chosen so this lands exactly on the guest byte in the RAM window.
fn emit_hit_host_addr(f: &mut FuncBuilder, va_local: u32, eaddr: u32) {
    f.local_get(va_local);
    f.local_get(eaddr);
    f.i64_load(0, TlbLayout::ADDEND_OFF);
    f.i64_add();
    f.i32_wrap_i64();
}

#[allow(clippy::too_many_arguments)]
fn emit_load_tlb(
    f: &mut FuncBuilder,
    regs: &mut Regs,
    abi: &Abi,
    rs1: u8,
    imm: i64,
    kind: i32,
    pc: u64,
    retired_before: u64,
) {
    let tlb = &abi.tlb;
    let width = load_kind_width(kind);
    let va = f.local(ValType::I64);
    let eaddr = f.local(ValType::I32);
    // va = rs1 + imm
    push_reg(f, regs, abi, rs1);
    f.i64_const(imm);
    f.i64_add();
    f.local_set(va);
    emit_slot_addr(f, tlb, va, tlb.read_base, eaddr);
    emit_hit_predicate(f, va, eaddr, width);
    f.if_(BlockType::Value(ValType::I64));
    // HIT: raw width/sign-extending load at the host address.
    emit_hit_host_addr(f, va, eaddr);
    match kind {
        load_kind::LB => f.i64_load8_s(0, 0),
        load_kind::LBU => f.i64_load8_u(0, 0),
        load_kind::LH => f.i64_load16_s(0, 0),
        load_kind::LHU => f.i64_load16_u(0, 0),
        load_kind::LW => f.i64_load32_s(0, 0),
        load_kind::LWU => f.i64_load32_u(0, 0),
        load_kind::LD => f.i64_load(0, 0),
        _ => unreachable!("bad load kind"),
    }
    f.else_();
    // MISS: the softmmu does the whole access (translate + PMP + RAM/MMIO) and fills the TLB.
    writeback(f, regs, abi);
    write_pc_const(f, regs, abi, pc);
    record_chain_retired(f, regs, abi, retired_before);
    f.local_get(va);
    f.i32_const(kind);
    f.call(LOAD_IMPORT);
    f.end();
}

#[allow(clippy::too_many_arguments)]
fn emit_store_tlb(
    f: &mut FuncBuilder,
    regs: &mut Regs,
    abi: &Abi,
    rs1: u8,
    source: StoreSource,
    imm: i64,
    width: i32,
    pc: u64,
    retired_before: u64,
) {
    let tlb = &abi.tlb;
    let w = i64::from(width);
    let va = f.local(ValType::I64);
    let eaddr = f.local(ValType::I32);
    // Materialize BOTH source registers into locals in the COMMON path, before the branch. If `rs2`
    // were loaded lazily inside one arm, the other arm would see an uninitialized (zero) local — a
    // silent wrong-value store. (This is the store analogue of always pre-loading the address base.)
    push_reg(f, regs, abi, rs1);
    f.i64_const(imm);
    f.i64_add();
    f.local_set(va);
    let sval = f.local(ValType::I64);
    push_store_source(f, regs, abi, source);
    f.local_set(sval);
    // Store uses the WRITE array — a read-only page is never filled here, so its store always misses
    // to the softmmu, which faults exactly as the interpreter.
    emit_slot_addr(f, tlb, va, tlb.write_base, eaddr);
    emit_hit_predicate(f, va, eaddr, w);
    f.if_(BlockType::Empty);
    if abi.store_log_capacity == 0 {
        // HIT: raw store [host_addr, value]. The standalone translator ABI deliberately keeps
        // this historical mode available for the focused inline-TLB differential harness.
        emit_hit_host_addr(f, va, eaddr);
        f.local_get(sval);
        match width {
            1 => f.i64_store8(0, 0),
            2 => f.i64_store16(0, 0),
            4 => f.i64_store32(0, 0),
            8 => f.i64_store(0, 0),
            _ => unreachable!("bad store width"),
        }
    } else {
        // The integrated browser ABI cannot let a raw store disappear from the host's reservation
        // and code-write accounting. Keep a bounded commit record beside the chain header; when it
        // fills, use the exact imported path for that store instead of risking an unlogged effect.
        let count = f.local(ValType::I64);
        let host_addr = f.local(ValType::I32);
        let record = f.local(ValType::I32);
        f.local_get(STATE_BASE);
        f.i64_load(ALIGN8, abi.store_log_count);
        f.local_tee(count);
        f.i64_const(i64::from(abi.store_log_capacity));
        f.i64_lt_u();
        f.if_(BlockType::Empty);
        emit_hit_host_addr(f, va, eaddr);
        f.local_set(host_addr);
        f.local_get(host_addr);
        f.local_get(sval);
        match width {
            1 => f.i64_store8(0, 0),
            2 => f.i64_store16(0, 0),
            4 => f.i64_store32(0, 0),
            8 => f.i64_store(0, 0),
            _ => unreachable!("bad store width"),
        }

        // record = state_base + store_log_base + count * entry_bytes.
        f.local_get(STATE_BASE);
        f.i32_const(abi.store_log_base as i32);
        f.i32_add();
        f.local_get(count);
        f.i64_const(i64::from(wasm_vm_core::jit::abi::CHAIN_STORE_ENTRY_BYTES));
        f.i64_mul();
        f.i32_wrap_i64();
        f.i32_add();
        f.local_set(record);
        f.local_get(record);
        f.local_get(va);
        f.i64_store(ALIGN8, 0);
        f.local_get(record);
        f.local_get(host_addr);
        f.i64_extend_i32_u();
        f.i64_const(i64::from(abi.tlb.ram_base));
        f.i64_sub();
        f.i64_const(abi.tlb.dram_base as i64);
        f.i64_add();
        f.i64_store(ALIGN8, 8);
        f.local_get(record);
        f.i64_const(i64::from(width));
        f.i64_store(ALIGN8, 16);

        // Publish the record only after the raw store has committed. The host sees the count after
        // the module returns and therefore never processes a speculative/faulting store.
        f.local_get(STATE_BASE);
        f.local_get(count);
        f.i64_const(1);
        f.i64_add();
        f.i64_store(ALIGN8, abi.store_log_count);
        if abi.direct_chain && abi.code_pages_base != 0 {
            // The raw bytes are visible immediately, but page invalidation is host-owned. Keep the
            // chain fused for ordinary data pages; a one-byte bitmap marks any physical RAM page
            // that currently has live compiled code and forces the host commit before that code can
            // be entered again.
            f.local_get(host_addr);
            f.i32_const(tlb.ram_base as i32);
            f.i32_sub();
            f.i32_const(12);
            f.i32_shr_u();
            f.i32_const(abi.code_pages_base as i32);
            f.i32_add();
            f.i32_load8_u(0, 0);
            f.if_(BlockType::Empty);
            f.local_get(STATE_BASE);
            f.i32_const(1);
            f.i32_store8(0, abi.chain_abort);
            f.end();
        }
        f.else_();
        // A full log takes the exact slow path, which also applies reservation invalidation and
        // code-write logging before the current block returns.
        emit_store_import(f, regs, abi, va, sval, width, pc, retired_before);
        f.end();
    }
    f.else_();
    // MISS: softmmu performs the access + fills the TLB.
    emit_store_import(f, regs, abi, va, sval, width, pc, retired_before);
    f.end();
}

/// Emit the exact imported store slow path, including the precise-state preamble. Inline-TLB hits
/// are non-trapping raw RAM operations and skip this writeback; only a miss or a full commit log
/// needs to expose the current locals before crossing into Rust.
#[allow(clippy::too_many_arguments)]
fn emit_store_import(
    f: &mut FuncBuilder,
    regs: &Regs,
    abi: &Abi,
    va: u32,
    sval: u32,
    width: i32,
    pc: u64,
    retired_before: u64,
) {
    writeback(f, regs, abi);
    write_pc_const(f, regs, abi, pc);
    record_chain_retired(f, regs, abi, retired_before);
    f.local_get(va);
    f.local_get(sval);
    f.i32_const(width);
    f.call(STORE_IMPORT);
}

// ── M extension: multiply-high and guarded divide/remainder (E4-T13) ─────────
//
// The two semantic mines this ticket exists to defuse:
//
// 1. **Divide by zero and INT_MIN/−1 overflow.** wasm `i64.div_s/div_u/rem_s/rem_u` (and the i32
//    forms) *trap* on a zero divisor and on the signed `INT_MIN / -1` overflow, whereas RISC-V
//    *defines* results (`div/0 → -1`, `divu/0 → 2^XLEN-1`, `rem/0 → dividend`, overflow →
//    `div=INT_MIN, rem=0`). A trap here would escape the generated function as a wasm trap — never
//    allowed. So the divisor fed to the wasm op is *sanitized* to `1` in exactly the cases that would
//    trap (making the wasm op total and harmless), and a `select` afterwards substitutes the
//    architectural result. With denom forced to 1: `Div` overflow yields `a/1 == INT_MIN` (already
//    correct, no extra select needed) and `Rem` overflow yields `a%1 == 0` (correct); only the
//    zero-divisor case needs the final `select`.
//
// 2. **MULH / MULHSU / MULHU** have no single wasm opcode. We compose the high 64 bits of the 64×64
//    product from four 32-bit partial products (schoolbook long multiplication, all unsigned), giving
//    the *unsigned* high word; the signed variants then apply the standard two's-complement
//    corrections `high_signed = high_unsigned - (a<0 ? b : 0) - (b<0 ? a : 0)` (MULH) or just
//    `- (a<0 ? b : 0)` (MULHSU, whose rs1 is signed and rs2 unsigned).

#[derive(Clone, Copy)]
enum MulhKind {
    /// MULH — both operands signed.
    Ss,
    /// MULHSU — rs1 signed, rs2 unsigned (the asymmetric one).
    Su,
    /// MULHU — both operands unsigned.
    Uu,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DivKind {
    Div,
    Divu,
    Rem,
    Remu,
}

/// Leave the *unsigned* high 64 bits of `a_local * b_local` (both i64) on the wasm stack, composed
/// from four 32-bit partial products so no wider-than-64 arithmetic is needed:
/// `hi = ah*bh + (al*bh>>32) + (ah*bl>>32) + ((al*bl>>32 + (al*bh&M) + (ah*bl&M)) >> 32)`.
fn emit_mul_high_unsigned(f: &mut FuncBuilder, a_local: u32, b_local: u32) {
    const M: i64 = 0xFFFF_FFFF;
    let al = f.local(ValType::I64);
    let ah = f.local(ValType::I64);
    let bl = f.local(ValType::I64);
    let bh = f.local(ValType::I64);
    let lh = f.local(ValType::I64); // al*bh
    let hl = f.local(ValType::I64); // ah*bl
    // Split both operands into 32-bit halves.
    f.local_get(a_local);
    f.i64_const(M);
    f.i64_and();
    f.local_set(al);
    f.local_get(a_local);
    f.i64_const(32);
    f.i64_shr_u();
    f.local_set(ah);
    f.local_get(b_local);
    f.i64_const(M);
    f.i64_and();
    f.local_set(bl);
    f.local_get(b_local);
    f.i64_const(32);
    f.i64_shr_u();
    f.local_set(bh);
    // lh = al*bh, hl = ah*bl (each < 2^64, no overflow).
    f.local_get(al);
    f.local_get(bh);
    f.i64_mul();
    f.local_set(lh);
    f.local_get(ah);
    f.local_get(bl);
    f.i64_mul();
    f.local_set(hl);
    // cross = (al*bl >> 32) + (lh & M) + (hl & M)
    f.local_get(al);
    f.local_get(bl);
    f.i64_mul();
    f.i64_const(32);
    f.i64_shr_u();
    f.local_get(lh);
    f.i64_const(M);
    f.i64_and();
    f.i64_add();
    f.local_get(hl);
    f.i64_const(M);
    f.i64_and();
    f.i64_add();
    // >> 32 → carry into the high word
    f.i64_const(32);
    f.i64_shr_u();
    // + ah*bh
    f.local_get(ah);
    f.local_get(bh);
    f.i64_mul();
    f.i64_add();
    // + lh>>32
    f.local_get(lh);
    f.i64_const(32);
    f.i64_shr_u();
    f.i64_add();
    // + hl>>32
    f.local_get(hl);
    f.i64_const(32);
    f.i64_shr_u();
    f.i64_add();
}

fn emit_mulh(
    f: &mut FuncBuilder,
    regs: &mut Regs,
    abi: &Abi,
    rd: u8,
    rs1: u8,
    rs2: u8,
    kind: MulhKind,
) {
    let a = f.local(ValType::I64);
    let b = f.local(ValType::I64);
    push_reg(f, regs, abi, rs1);
    f.local_set(a);
    push_reg(f, regs, abi, rs2);
    f.local_set(b);
    emit_mul_high_unsigned(f, a, b);
    // Signed corrections (two's-complement identity). rs1 is `a`, rs2 is `b`.
    match kind {
        MulhKind::Uu => {}
        MulhKind::Su => {
            // high_signed(a signed × b unsigned) = high_unsigned - (a<0 ? b : 0)
            f.local_get(b);
            f.i64_const(0);
            f.local_get(a);
            f.i64_const(0);
            f.i64_lt_s(); // a < 0
            f.select();
            f.i64_sub();
        }
        MulhKind::Ss => {
            // high_signed = high_unsigned - (b<0 ? a : 0) - (a<0 ? b : 0)
            f.local_get(a);
            f.i64_const(0);
            f.local_get(b);
            f.i64_const(0);
            f.i64_lt_s(); // b < 0
            f.select();
            f.i64_sub();
            f.local_get(b);
            f.i64_const(0);
            f.local_get(a);
            f.i64_const(0);
            f.i64_lt_s(); // a < 0
            f.select();
            f.i64_sub();
        }
    }
    set_reg(f, regs, rd);
}

/// Guarded RV64 (XLEN) divide/remainder — see the section header for why the divisor is sanitized.
fn emit_div_rem64(
    f: &mut FuncBuilder,
    regs: &mut Regs,
    abi: &Abi,
    rd: u8,
    rs1: u8,
    rs2: u8,
    kind: DivKind,
) {
    let a = f.local(ValType::I64);
    let b = f.local(ValType::I64);
    let denom = f.local(ValType::I64);
    let q = f.local(ValType::I64);
    push_reg(f, regs, abi, rs1);
    f.local_set(a);
    push_reg(f, regs, abi, rs2);
    f.local_set(b);
    // denom = sanitize(b): force to 1 in the cases the wasm op would trap on.
    f.i64_const(1); // value chosen when the guard fires
    f.local_get(b); // value otherwise
    match kind {
        DivKind::Div | DivKind::Rem => {
            // guard = (b == 0) | (a == INT64_MIN & b == -1)
            f.local_get(b);
            f.i64_eqz();
            f.local_get(a);
            f.i64_const(i64::MIN);
            f.i64_eq();
            f.local_get(b);
            f.i64_const(-1);
            f.i64_eq();
            f.i32_and();
            f.i32_or();
        }
        DivKind::Divu | DivKind::Remu => {
            // guard = (b == 0) — unsigned ops have no overflow case.
            f.local_get(b);
            f.i64_eqz();
        }
    }
    f.select();
    f.local_set(denom);
    // Raw (now trap-free) wasm op.
    f.local_get(a);
    f.local_get(denom);
    match kind {
        DivKind::Div => f.i64_div_s(),
        DivKind::Divu => f.i64_div_u(),
        DivKind::Rem => f.i64_rem_s(),
        DivKind::Remu => f.i64_rem_u(),
    }
    f.local_set(q);
    if mutation_is(mut_hooks::DIV_ZERO_WRONG) {
        // BUG (E4-T25 injected): drop the architectural divide-by-zero override, so x/0 yields the
        // sanitized x/1 == x instead of the RISC-V-defined -1 (div) / dividend (rem).
        f.local_get(q);
    } else {
        // Architectural override for the zero-divisor case. (Overflow is already correct: with
        // denom==1, Div gives a/1==INT_MIN and Rem gives a%1==0.)
        match kind {
            DivKind::Div | DivKind::Divu => f.i64_const(-1), // div/0 → all-ones (−1 == u64::MAX)
            DivKind::Rem | DivKind::Remu => f.local_get(a),  // rem/0 → dividend
        }
        f.local_get(q);
        f.local_get(b);
        f.i64_eqz(); // cond: divisor was zero
        f.select();
    }
    set_reg(f, regs, rd);
}

/// Guarded 32-bit (`*W`) divide/remainder: compute on the low 32 bits, then sign-extend to 64.
fn emit_div_rem32(
    f: &mut FuncBuilder,
    regs: &mut Regs,
    abi: &Abi,
    rd: u8,
    rs1: u8,
    rs2: u8,
    kind: DivKind,
) {
    let a = f.local(ValType::I32);
    let b = f.local(ValType::I32);
    let denom = f.local(ValType::I32);
    let q = f.local(ValType::I32);
    push_reg_i32(f, regs, abi, rs1);
    f.local_set(a);
    push_reg_i32(f, regs, abi, rs2);
    f.local_set(b);
    f.i32_const(1);
    f.local_get(b);
    match kind {
        DivKind::Div | DivKind::Rem => {
            // guard = (b == 0) | (a == INT32_MIN & b == -1)
            f.local_get(b);
            f.i32_eqz();
            f.local_get(a);
            f.i32_const(i32::MIN);
            f.i32_eq();
            f.local_get(b);
            f.i32_const(-1);
            f.i32_eq();
            f.i32_and();
            f.i32_or();
        }
        DivKind::Divu | DivKind::Remu => {
            f.local_get(b);
            f.i32_eqz();
        }
    }
    f.select();
    f.local_set(denom);
    f.local_get(a);
    f.local_get(denom);
    match kind {
        DivKind::Div => f.i32_div_s(),
        DivKind::Divu => f.i32_div_u(),
        DivKind::Rem => f.i32_rem_s(),
        DivKind::Remu => f.i32_rem_u(),
    }
    f.local_set(q);
    match kind {
        DivKind::Div | DivKind::Divu => f.i32_const(-1),
        DivKind::Rem | DivKind::Remu => f.local_get(a),
    }
    f.local_get(q);
    f.local_get(b);
    f.i32_eqz();
    f.select();
    // *W results are always sign-extended from bit 31 (DIVUW's 0xFFFF_FFFF reads back as all-ones).
    f.i64_extend_i32_s();
    set_reg(f, regs, rd);
}

// ── terminator lowering ─────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn emit_terminator(
    f: &mut FuncBuilder,
    regs: &mut Regs,
    abi: &Abi,
    instr: Instr,
    pc: u64,
    pc_next: u64,
    intra: [Option<u32>; 2],
    intra_nops: [Option<u64>; 2],
    static_links: [Option<StaticLink>; 2],
    static_dynamic: [bool; 2],
    source_host_page: u32,
    retired: u64,
    run_ty: u32,
) {
    use Instr::*;
    match instr {
        Beq { rs1, rs2, imm } => emit_branch(
            f,
            regs,
            abi,
            rs1,
            rs2,
            imm,
            pc,
            pc_next,
            Cmp::Eq,
            intra,
            intra_nops,
            static_links,
            static_dynamic,
            source_host_page,
            retired,
            run_ty,
        ),
        Bne { rs1, rs2, imm } => emit_branch(
            f,
            regs,
            abi,
            rs1,
            rs2,
            imm,
            pc,
            pc_next,
            Cmp::Ne,
            intra,
            intra_nops,
            static_links,
            static_dynamic,
            source_host_page,
            retired,
            run_ty,
        ),
        Blt { rs1, rs2, imm } => emit_branch(
            f,
            regs,
            abi,
            rs1,
            rs2,
            imm,
            pc,
            pc_next,
            Cmp::Lt,
            intra,
            intra_nops,
            static_links,
            static_dynamic,
            source_host_page,
            retired,
            run_ty,
        ),
        Bge { rs1, rs2, imm } => emit_branch(
            f,
            regs,
            abi,
            rs1,
            rs2,
            imm,
            pc,
            pc_next,
            Cmp::Ge,
            intra,
            intra_nops,
            static_links,
            static_dynamic,
            source_host_page,
            retired,
            run_ty,
        ),
        Bltu { rs1, rs2, imm } => emit_branch(
            f,
            regs,
            abi,
            rs1,
            rs2,
            imm,
            pc,
            pc_next,
            Cmp::Ltu,
            intra,
            intra_nops,
            static_links,
            static_dynamic,
            source_host_page,
            retired,
            run_ty,
        ),
        Bgeu { rs1, rs2, imm } => emit_branch(
            f,
            regs,
            abi,
            rs1,
            rs2,
            imm,
            pc,
            pc_next,
            Cmp::Geu,
            intra,
            intra_nops,
            static_links,
            static_dynamic,
            source_host_page,
            retired,
            run_ty,
        ),
        Jal { rd, imm } => {
            // link = pc + insn_len; target = pc + imm (both PC-relative → virtual, E4-T16)
            if rd != 0 {
                push_pc_rel(f, regs, pc_next);
                set_reg(f, regs, rd);
            }
            emit_exit(
                f,
                regs,
                abi,
                ExitCode::BranchTaken,
                PcSrc::Const(pc.wrapping_add(imm as u64)),
                intra[0],
                intra_nops[0],
                static_links[0],
                static_dynamic[0],
                source_host_page,
                retired,
                run_ty,
            );
        }
        Jalr { rd, rs1, imm } => {
            // target = (rs1 + imm) & !1, computed from the OLD rs1 before the link overwrites rd.
            let scratch = f.local(ValType::I64);
            push_reg(f, regs, abi, rs1);
            f.i64_const(imm);
            f.i64_add();
            if !mutation_is(mut_hooks::JALR_NO_CLEAR_BIT0) {
                f.i64_const(-2); // 0xFFFF_FFFF_FFFF_FFFE == !1 — clears bit 0
                f.i64_and();
            }
            // BUG (E4-T25 injected) when JALR_NO_CLEAR_BIT0: the `& !1` above is omitted, leaving the
            // low bit set on an odd computed target.
            f.local_set(scratch);
            if rd != 0 {
                // link = pc + insn_len is PC-relative → virtual (E4-T16). The jalr TARGET in
                // `scratch` came from a register (already a virtual address), so it is unchanged.
                push_pc_rel(f, regs, pc_next);
                set_reg(f, regs, rd);
            }
            // A `jalr` target is a runtime register value — never a static intra-batch edge.
            emit_exit(
                f,
                regs,
                abi,
                ExitCode::BranchTaken,
                PcSrc::Local(scratch),
                None,
                None,
                None,
                false,
                source_host_page,
                retired,
                run_ty,
            );
        }
        Ecall => emit_trap(f, regs, abi, pc, 11, retired - 1),
        Ebreak => emit_trap(f, regs, abi, pc, 3, retired - 1),
        // Inline fflags/frm/fcsr access. As a Zicsr op it ends the block; its successor is a
        // fresh block entry, so it takes the plain host exit (no static/dynamic chaining).
        Csrrw { .. }
        | Csrrs { .. }
        | Csrrc { .. }
        | Csrrwi { .. }
        | Csrrsi { .. }
        | Csrrci { .. } => {
            fp_ext::emit_fp_csr(f, regs, abi, instr);
            emit_exit(
                f,
                regs,
                abi,
                ExitCode::Fallthrough,
                PcSrc::Const(pc_next),
                None,
                None,
                None,
                false,
                source_host_page,
                retired,
                run_ty,
            );
        }
        // FENCE / FENCE.I retire as a no-op in the single-thread model; resume at the next PC (edge 0).
        Fence { .. } | FenceI => {
            emit_exit(
                f,
                regs,
                abi,
                ExitCode::Fallthrough,
                PcSrc::Const(pc_next),
                if abi.direct_chain { None } else { intra[0] },
                None,
                None,
                false,
                source_host_page,
                retired,
                run_ty,
            );
        }
        _ => unreachable!("emit_terminator on a non-terminator / out-of-scope op"),
    }
}

#[derive(Clone, Copy)]
enum Cmp {
    Eq,
    Ne,
    Lt,
    Ge,
    Ltu,
    Geu,
}

#[allow(clippy::too_many_arguments)]
fn emit_branch(
    f: &mut FuncBuilder,
    regs: &mut Regs,
    abi: &Abi,
    rs1: u8,
    rs2: u8,
    imm: i64,
    pc: u64,
    pc_next: u64,
    cmp: Cmp,
    intra: [Option<u32>; 2],
    intra_nops: [Option<u64>; 2],
    static_links: [Option<StaticLink>; 2],
    static_dynamic: [bool; 2],
    source_host_page: u32,
    retired: u64,
    run_ty: u32,
) {
    push_reg(f, regs, abi, rs1);
    push_reg(f, regs, abi, rs2);
    match cmp {
        Cmp::Eq => f.i64_eq(),
        Cmp::Ne => f.i64_ne(),
        Cmp::Lt => f.i64_lt_s(),
        Cmp::Ge => f.i64_ge_s(),
        Cmp::Ltu => f.i64_lt_u(),
        Cmp::Geu => f.i64_ge_u(),
    }
    // Taken path (edge 0): resume at pc + imm.
    f.if_(BlockType::Empty);
    if mutation_is(mut_hooks::TAKEN_BRANCH_NO_WRITEBACK) {
        // BUG (E4-T25 injected): the taken exit writes exit_pc + reason but SKIPS the dirty-register
        // writeback, so any register dirtied before the branch is never flushed to memory.
        let target = pc.wrapping_add(imm as u64);
        write_pc_const(f, regs, abi, target);
        write_reason(f, abi, ExitCode::BranchTaken);
        record_chain_retired(f, regs, abi, retired);
        f.i32_const(ExitCode::BranchTaken as i32);
        f.return_();
    } else {
        emit_exit(
            f,
            regs,
            abi,
            ExitCode::BranchTaken,
            PcSrc::Const(pc.wrapping_add(imm as u64)),
            intra[0],
            intra_nops[0],
            static_links[0],
            static_dynamic[0],
            source_host_page,
            retired,
            run_ty,
        );
    }
    f.end();
    // Not-taken fall-through (edge 1): resume at pc + insn_len. The dirty set is identical on both
    // edges (a branch reads but never writes registers), so both exits flush the same registers.
    emit_exit(
        f,
        regs,
        abi,
        ExitCode::Fallthrough,
        PcSrc::Const(pc_next),
        intra[1],
        intra_nops[1],
        static_links[1],
        static_dynamic[1],
        source_host_page,
        retired,
        run_ty,
    );
}

fn emit_trap(f: &mut FuncBuilder, regs: &mut Regs, abi: &Abi, pc: u64, cause: i64, retired: u64) {
    writeback(f, regs, abi);
    write_pc_const(f, regs, abi, pc); // trap leaves PC at the faulting instruction
    record_chain_retired(f, regs, abi, retired);
    write_info_const(f, abi, cause);
    write_reason(f, abi, ExitCode::Trap);
    f.i32_const(ExitCode::Trap as i32);
    f.return_();
}
