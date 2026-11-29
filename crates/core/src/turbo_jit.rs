//! E4-T40c2: the machine side of compiled page units for the turbo run loop (`turbo.rs`).
//!
//! A *page unit* is generated code for the decoded blocks of one physical 4 KiB code page
//! (`jit_translate::page_unit` builds it). It runs those blocks directly on this machine's own
//! state — the integer registers and PC, the fast TLB the interpreter uses, guest RAM, the RAM
//! dirty bitmap and the block cache's code-page filter — through the addresses of a
//! [`TurboLayout`]. Nothing is copied in or out, so after a call the machine is in exactly the state
//! the turbo loop's inline path would have left after retiring the same instructions.
//!
//! # Contract of a unit call
//!
//! The caller has just done the turbo loop's block entry for the unit's first block
//! ([`Machine::turbo_unit_entry`]: the fetch translation and the cache lookup) and holds the
//! conditions under which the turbo loop runs ops inline ([`Machine::turbo_unit_inputs`]: no debug
//! trigger armed, no LR/SC reservation live), with the machine's current [`TurboLayout`] equal to
//! the one the unit was compiled for. It passes the entry's page offset, the work budget, the
//! retirements left before the timer horizon, and the [`TurboInputs`].
//!
//! The unit runs block after block. Each block is entered only if it fits in the budget (so the
//! budget never expires mid-block: the interpreter takes over at that block's boundary instead).
//! Every block after the first is entered only below the horizon, and only after the page's
//! fetch-TLB entry has been probed as `enter_block` probes it (the same tag, stamp and PMP-revision
//! test, the same hit count), and found to translate to the unit's own physical page. Control
//! stays in the unit while it transfers to another compiled block of the same page; anything else
//! returns. It returns a packed [`UnitExit`]:
//!
//! * [`UNIT_BOUNDARY`] — stopped at a block boundary, before entering the block at `regs.pc`.
//!   `block` and `op` name the last block the call completed and its op count (0 if none): the
//!   retirements since that block's boundary, which the turbo loop's `time` shadow belongs to.
//! * [`UNIT_BAIL`] — op `op` of unit block `block` needs the ordinary executor (an op the unit does
//!   not compile, a misaligned access, a fast-TLB miss); `regs.pc` is its address and it has
//!   touched nothing. Ops `0..op` of that block retired.
//! * [`UNIT_CODE_WRITE`] — op `op - 1` of unit block `block` was a store to a frame the code filter
//!   flags (frame in the machine's unit exit cell); it retired, and the caller runs the ordinary
//!   page invalidation before anything else executes.
//!
//! `retired` counts every instruction retired by the call. All register writes are in memory on
//! return.
//!
//! E4-T40c6: with a frame → unit table (`TurboLayout::unit_table`), a unit leaving its page may
//! continue in the unit of the page it transfers to (see `jit_translate::page_unit`); the call then
//! ends in another unit, whose physical frame is in exit cell 1 — `block` and `op` of a bail or code
//! write refer to that unit — and exit cell 2 counts the continuations.

use crate::Machine;
use crate::dispatch::DecodedBlock;
use alloc::rc::Rc;
use alloc::vec::Vec;

/// Stopped at a block boundary before entering the block at `regs.pc`.
pub const UNIT_BOUNDARY: u8 = 0;
/// The op at (`block`, `op`) needs the ordinary executor; it has touched nothing.
pub const UNIT_BAIL: u8 = 1;
/// The op before (`block`, `op`) stored to a frame that may hold code.
pub const UNIT_CODE_WRITE: u8 = 2;

/// A unit call's result, packed into the unit function's `i64` return value as
/// `retired | status << 32 | op << 40 | block << 48`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitExit {
    /// Instructions retired by the call.
    pub retired: u32,
    /// [`UNIT_BOUNDARY`], [`UNIT_BAIL`] or [`UNIT_CODE_WRITE`].
    pub status: u8,
    /// Op index inside `block` (meaningful for a bail or a code write).
    pub op: u8,
    /// Index of the block in the unit's block list (meaningful for a bail or a code write).
    pub block: u16,
}

impl UnitExit {
    /// Decode a unit function's return value.
    pub fn unpack(value: u64) -> Self {
        UnitExit {
            retired: value as u32,
            status: (value >> 32) as u8,
            op: (value >> 40) as u8,
            block: (value >> 48) as u16,
        }
    }
}

/// Where the fast TLB lives and the constants of its lookup (see `Tlb::fast_lookup`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FastTlbGeometry {
    /// Host address of the first entry: `per_kind` entries of `entry_bytes` per access kind, in
    /// the order fetch, load, store. An entry is `{tag: u64, addend: u64, stamp: u64}`.
    pub entries: usize,
    /// Host address of `slot_stamp[0]`.
    pub slot_stamp: usize,
    /// Host address of the PMP revision live entries were validated under.
    pub pmp_rev: usize,
    /// Host address of the TLB hit counter.
    pub hits: usize,
    pub entry_bytes: u32,
    pub per_kind: u32,
    /// log2 of `per_kind`.
    pub index_bits: u32,
    /// Shift of the context bits inside a tag.
    pub ctx_shift: u32,
    /// Mask turning a stamp into its slot index.
    pub stamp_slot_mask: u64,
    /// Stamps whose slot is below this count as architectural TLB hits.
    pub arch_slots: u64,
}

/// Every address and constant a unit has baked in, as offsets from the base of the wasm memory
/// the unit runs in (0 in the browser, where the machine lives in that memory). A unit is valid
/// only while the machine's current layout equals the one it was compiled for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurboLayout {
    /// `x[0]` of the integer registers (32 little-endian `u64`; x0 is never written).
    pub xregs: u32,
    /// The PC.
    pub pc: u32,
    /// The fast TLB, its addresses rebased like every other field.
    pub tlb: FastTlbGeometry,
    /// Guest RAM: offset of its first byte, its guest base address and its length.
    pub ram: u32,
    pub ram_base: u64,
    pub ram_len: u64,
    /// The keyframe dirty bitmap (one bit per 4 KiB page of RAM: word `page / 64`, bit
    /// `page % 64`), or `None` when a store marks nothing.
    pub dirty: Option<u32>,
    /// The code-page filter's bit words and bucket mask, or `None` while RAM stores are not
    /// tracked for code invalidation (no store can then hit cached code).
    pub code_filter: Option<(u32, u64)>,
    /// The unit exit cells (three `u64`): the frame of a [`UNIT_CODE_WRITE`] store, the physical
    /// frame of the unit the call ended in (E4-T40c6: a call may continue in other pages' units),
    /// and a count of such continuations.
    pub exit_cell: u32,
    /// E4-T40c6: the machine's frame → unit table, when units may continue in each other.
    pub unit_table: Option<UnitTable>,
}

/// E4-T40c6: where a unit finds the unit of another physical page: `u32` entries, one per RAM
/// frame from `base_frame`, holding `table index + 1` of the frame's unit's `run` (0: none) in the
/// function table units call through (`env.table`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitTable {
    pub addr: u32,
    pub frames: u32,
    pub base_frame: u64,
}

/// The per-call inputs of a unit: the turbo loop's inline data context and the fetch context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurboInputs {
    /// Fast-TLB context of a load and of a store.
    pub load_ctx: u64,
    pub store_ctx: u64,
    /// The current PMP revision.
    pub pmp_rev: u64,
    /// The fetch context (the privilege mode), as `enter_block`'s fetch translation uses it.
    pub fetch_ctx: u64,
}

#[cfg(not(feature = "zicsr-stub"))]
fn rebase(addr: usize, base: usize) -> Option<u32> {
    u32::try_from(addr.checked_sub(base)?).ok()
}

/// Whether this build has the compiled tier's machine side. Core's quarantined `zicsr-stub` build
/// compiles the turbo loop out; there the hooks below exist but report nothing to run (no layout,
/// no inputs, no cached blocks), and tests of compiled units skip.
pub const COMPILED_TIER: bool = cfg!(not(feature = "zicsr-stub"));

#[cfg(not(feature = "zicsr-stub"))]
impl Machine {
    /// This machine's [`TurboLayout`] relative to `base`, or `None` if some piece of the state a
    /// unit touches does not lie within 4 GiB above `base`.
    pub fn turbo_layout(&self, base: usize) -> Option<TurboLayout> {
        let (xregs, pc) = self.hart.regs.turbo_jit_addrs();
        let g = self.hart.tlb.turbo_jit_geometry();
        let (ram, ram_base, ram_len, dirty) = self.bus.ram().turbo_jit_addrs();
        let code_filter = if self.bus.tracks_code_writes() {
            let (bits, mask) = self.block_cache.code_filter_addrs();
            Some((rebase(bits, base)?, mask))
        } else {
            None
        };
        let dirty = match dirty {
            Some(d) => Some(rebase(d, base)?),
            None => None,
        };
        // The highest byte a unit can touch must be addressable too.
        rebase(ram.checked_add(usize::try_from(ram_len).ok()?)?, base)?;
        Some(TurboLayout {
            xregs: rebase(xregs, base)?,
            pc: rebase(pc, base)?,
            tlb: FastTlbGeometry {
                entries: rebase(g.entries, base)? as usize,
                slot_stamp: rebase(g.slot_stamp, base)? as usize,
                pmp_rev: rebase(g.pmp_rev, base)? as usize,
                hits: rebase(g.hits, base)? as usize,
                ..g
            },
            ram: rebase(ram, base)?,
            ram_base,
            ram_len,
            dirty,
            code_filter,
            exit_cell: rebase(self.turbo_unit_exit.as_ptr() as usize, base)?,
            unit_table: None,
        })
    }

    /// The inputs of a unit call now, or `None` when the turbo loop could not run ops inline
    /// (a debug trigger is armed) or a unit must not run (an LR/SC reservation is live: a unit's
    /// stores do not clear it).
    pub fn turbo_unit_inputs(&self) -> Option<TurboInputs> {
        if self.hart.resv.is_some() {
            return None;
        }
        let (load_ctx, store_ctx, pmp_rev) = self.hart.turbo_ctx()?.parts();
        Some(TurboInputs {
            load_ctx,
            store_ctx,
            pmp_rev,
            fetch_ctx: self.hart.csr.mode as u64,
        })
    }

    /// The turbo loop's block entry at the current PC (fetch translation, block-cache lookup),
    /// leaving the block unstarted: `Some(physical entry address)` when a cached block now starts
    /// there, `None` when the entry op is not cacheable (it straddles a page).
    pub fn turbo_unit_entry(&mut self) -> Result<Option<u64>, crate::hart::Trap> {
        let pc = self.hart.regs.pc;
        self.enter_block(pc)?;
        Ok(self
            .block_cursor
            .take()
            .map(|cursor| cursor.block.phys_start))
    }

    /// After a [`UNIT_CODE_WRITE`] exit: the ordinary page invalidation the turbo loop runs for an
    /// inline store that may have hit cached code. Returns whether cached blocks were dropped.
    pub fn turbo_unit_code_write(&mut self, frame: u64) -> bool {
        self.block_cursor = None;
        self.bus.code_write_log_mut().push(frame);
        self.drain_code_writes_slow()
    }

    /// After a [`UNIT_BAIL`] or [`UNIT_CODE_WRITE`] exit inside `block` at op `idx` (the PC is
    /// that op's address): put the turbo loop's cursor back on it, as the inline path leaves it
    /// when it hands an op over or runs out of budget mid-block, so the next op continues the
    /// block instead of entering a new one. Nothing happens if the block has left the cache (a
    /// code write dropped it), when the next instruction is a block boundary.
    pub fn turbo_unit_resume(&mut self, block: &Rc<DecodedBlock>, idx: usize) {
        self.block_cursor =
            (block.is_live() && idx < block.ops.len()).then(|| crate::BlockCursor {
                block: Rc::clone(block),
                idx,
                next_va: self.hart.regs.pc,
            });
    }

    /// Whether the next instruction is a block boundary (the turbo loop's block entry point, where
    /// a unit may be called) rather than the continuation of the block being executed.
    pub fn turbo_unit_boundary(&self) -> bool {
        self.at_block_boundary()
    }

    /// The frame recorded by the last [`UNIT_CODE_WRITE`] exit.
    pub fn turbo_unit_exit_frame(&self) -> u64 {
        self.turbo_unit_exit[0].get()
    }

    /// A unit wrote registers in place; account for it as register writes are accounted.
    pub fn turbo_unit_wrote_registers(&mut self) {
        self.hart.regs.note_external_write();
    }

    /// The live decoded blocks whose entry lies in physical page `frame`.
    pub fn decoded_blocks_in_frame(&self, frame: u64) -> Vec<Rc<DecodedBlock>> {
        self.block_cache.live_blocks_in_frame(frame)
    }
}

/// The `zicsr-stub` build: no turbo loop, so nothing a unit could run on (see [`COMPILED_TIER`]).
#[cfg(feature = "zicsr-stub")]
#[allow(clippy::unused_self, unused_variables)]
impl Machine {
    pub fn turbo_layout(&self, base: usize) -> Option<TurboLayout> {
        None
    }
    pub fn turbo_unit_inputs(&self) -> Option<TurboInputs> {
        None
    }
    pub fn turbo_unit_entry(&mut self) -> Result<Option<u64>, crate::hart::Trap> {
        Ok(None)
    }
    pub fn turbo_unit_code_write(&mut self, frame: u64) -> bool {
        false
    }
    pub fn turbo_unit_resume(&mut self, block: &Rc<DecodedBlock>, idx: usize) {}
    pub fn turbo_unit_boundary(&self) -> bool {
        true
    }
    pub fn turbo_unit_exit_frame(&self) -> u64 {
        0
    }
    pub fn turbo_unit_wrote_registers(&mut self) {}
    pub fn decoded_blocks_in_frame(&self, frame: u64) -> Vec<Rc<DecodedBlock>> {
        Vec::new()
    }
}
