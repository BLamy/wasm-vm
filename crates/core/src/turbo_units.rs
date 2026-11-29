//! E4-T40c3: the turbo loop's compiled tier — when and how it runs page units.
//!
//! A host (the browser module, or the native CLI under wasmtime) implements [`PageUnitHost`]: it
//! compiles the decoded blocks of a physical code page into a unit (`jit_translate::page_unit`)
//! and runs it. The machine decides everything else: it counts block entries per page, asks for
//! a unit once a page is hot, keeps the unit only while its page's code, the block cache's
//! generation and the machine's [`TurboLayout`] are the ones it was compiled for, and calls it
//! from the turbo loop at a block entry (`turbo.rs`), accounting for what it retired exactly as
//! for inline execution.
//!
//! Units are an execution strategy, not state: turning them on or off, or a host that declines
//! every page, changes no guest-visible result. Core's quarantined `zicsr-stub` build has no
//! turbo loop: there a host is accepted and never used.
#![cfg_attr(feature = "zicsr-stub", allow(dead_code))]

use crate::Machine;
use crate::dispatch::{DecodedBlock, U64Map};
use crate::turbo_jit::{TurboInputs, TurboLayout};
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::vec::Vec;

/// A compiled page: the host's handle for it and, for each unit block, its page offset and its
/// index in the block slice it was compiled from.
#[derive(Debug, Clone)]
pub struct CompiledPage {
    pub handle: u32,
    pub offsets: Vec<u16>,
    pub sources: Vec<usize>,
}

/// The arguments of one unit call (see `turbo_jit`'s contract).
#[derive(Debug, Clone, Copy)]
pub struct UnitArgs {
    pub entry_offset: u32,
    pub budget: u64,
    pub horizon: u64,
    pub inputs: TurboInputs,
}

/// Compiles and runs page units for a machine.
pub trait PageUnitHost {
    /// Compile `blocks` (every one in physical page `frame`) for `layout`; `None` when nothing in
    /// them can be compiled.
    fn compile(
        &mut self,
        frame: u64,
        blocks: &[&DecodedBlock],
        layout: &TurboLayout,
    ) -> Option<CompiledPage>;

    /// Run unit `handle`: the unit function's packed result.
    fn call(&mut self, handle: u32, args: &UnitArgs) -> u64;

    /// The unit will not be called again.
    fn release(&mut self, handle: u32);

    /// E4-T40c6: whether this host's units may call each other: a unit's `run` sits at index
    /// `handle` of the function table units import as `env.table`, so a unit that leaves its page can
    /// continue in the next page's unit (`TurboLayout::unit_table`).
    fn chains(&self) -> bool {
        false
    }

    /// Handles are valid only while this stays the same: a host that must drop every unit at once
    /// (a runtime's instance limit) bumps it, and the machine compiles hot pages again.
    fn epoch(&self) -> u64 {
        0
    }
}

/// Counters for the compiled tier (diagnostics only, never machine state).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PageUnitStats {
    /// Pages compiled, and compile requests the host declined.
    pub compiled: u64,
    pub declined: u64,
    /// Units dropped: their page was written, the block cache flushed, or the layout moved.
    pub invalidated: u64,
    /// Calls, and the instructions they retired.
    pub calls: u64,
    pub retired: u64,
    /// Calls that stopped at a block boundary / handed an op over / ended after a code write.
    pub exit_boundary: u64,
    pub exit_bail: u64,
    pub exit_code_write: u64,
    /// Calls that retired nothing (the entry block did not fit the budget).
    pub empty: u64,
    /// E4-T40c6: times a unit continued in another page's unit inside a call.
    pub chains: u64,
    /// Whole-tier resets: the block cache flushed, the host's epoch or the layout key changed.
    pub resets: u64,
}

enum Slot {
    /// Block entries counted since the page was last compiled or dropped.
    Counting(u32),
    Compiled {
        handle: u32,
        /// What of the layout can move under a unit (see [`LayoutKey`]), as it was compiled.
        key: LayoutKey,
        /// The host epoch the handle belongs to.
        epoch: u64,
        generation: u64,
        offsets: Vec<u16>,
        /// Unit block `k` is `blocks[k]`.
        blocks: Vec<Rc<DecodedBlock>>,
        /// Entries at offsets the unit has no block for (blocks decoded after it was compiled).
        misses: u32,
        /// Times this page was compiled again for missed entries: each doubles the misses the
        /// next recompile waits for, so a page whose entries keep moving stops costing compiles.
        rebuilds: u32,
    },
}

/// The parts of a [`TurboLayout`] that can change while units exist: where the machine itself is
/// (the registers, the PC and the TLB's inline stamps, PMP revision and hit counter move with it;
/// the register array's address stands for them all), RAM's buffer (a restore), the dirty bitmap (a
/// dirty epoch replaces it; tracking on or off), and code-write tracking. Every other address a unit
/// bakes in is a heap allocation fixed for the machine's life (the fast-TLB entry array, the exit
/// cell) or changes only with the block cache, whose replacement drops every unit. Compared on
/// every call instead of the whole layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LayoutKey {
    machine: usize,
    ram: usize,
    dirty: Option<usize>,
    tracks_code_writes: bool,
}

impl Default for Slot {
    fn default() -> Self {
        Slot::Counting(0)
    }
}

pub(crate) struct PageUnits {
    host: Box<dyn PageUnitHost>,
    /// Block entries into a page before it is compiled (and entries the unit misses before it is
    /// compiled again with the page's current blocks).
    threshold: u32,
    /// E4-T40c12: entries a block of a still-counting page skips between lookups (0 for small
    /// thresholds); each lookup then counts `skip + 1` entries, so the threshold keeps its meaning.
    skip: u32,
    /// The base of the memory units run in (see [`TurboLayout`]).
    base: usize,
    pages: U64Map<Slot>,
    /// Recompiles so far of a page being compiled again (consumed when its unit is installed).
    rebuilds: U64Map<u32>,
    /// E4-T40c6: the frame → unit table (`TurboLayout::unit_table`), one entry per RAM frame from
    /// `base_frame`: `handle + 1` of the frame's live unit, 0 for none. Empty when the host's units
    /// do not chain. Units reach it in place, so its buffer never moves.
    table: Vec<u32>,
    base_frame: u64,
    /// What every live unit was compiled under; a change drops them all at the next call from the
    /// turbo loop (every chain of units starts there).
    generation: u64,
    epoch: u64,
    key: Option<LayoutKey>,
    pub(crate) stats: PageUnitStats,
}

/// What a block entry found for its page.
pub(crate) enum Found {
    /// A unit that has a block at the entry offset, and the layout key it was compiled with.
    Unit(u32, LayoutKey),
    /// Hot enough: compile now.
    Compile,
    /// Nothing to run.
    Cold,
}

impl PageUnits {
    fn table_entry(&mut self, frame: u64) -> Option<&mut u32> {
        let index = usize::try_from(frame.checked_sub(self.base_frame)?).ok()?;
        self.table.get_mut(index)
    }

    fn release_slot(&mut self, frame: u64) {
        if let Some(entry) = self.table_entry(frame) {
            *entry = 0;
        }
        if let Some(Slot::Compiled { handle, epoch, .. }) = self.pages.remove(&frame) {
            // A handle from an earlier host epoch is already gone (and its number may be reused).
            if epoch == self.host.epoch() {
                self.host.release(handle);
            }
            self.stats.invalidated += 1;
        }
    }

    /// A block entry at page offset `offset` of physical page `frame`, the block cache in
    /// `generation`.
    pub(crate) fn find(&mut self, frame: u64, offset: u16, generation: u64) -> Found {
        let threshold = self.threshold;
        let weight = self.skip + 1;
        let epoch = self.host.epoch();
        let slot = self.pages.get_or_insert_with(frame, || Slot::Counting(0));
        // The host dropped every unit: this handle is gone (nothing to release).
        if matches!(slot, Slot::Compiled { epoch: e, .. } if *e != epoch) {
            *slot = Slot::Counting(0);
            self.stats.invalidated += 1;
        }
        match slot {
            Slot::Counting(n) => {
                *n = n.saturating_add(weight);
                if *n >= threshold {
                    Found::Compile
                } else {
                    Found::Cold
                }
            }
            Slot::Compiled {
                generation: g,
                offsets,
                handle,
                key,
                misses,
                rebuilds,
                ..
            } => {
                if *g != generation {
                    self.release_slot(frame);
                    return Found::Cold;
                }
                if offsets.binary_search(&offset).is_ok() {
                    return Found::Unit(*handle, *key);
                }
                *misses = misses.saturating_add(weight);
                if *misses >= threshold.saturating_mul(1 << (*rebuilds).min(20)) {
                    let rebuilds = *rebuilds + 1;
                    self.release_slot(frame);
                    self.rebuilds.insert(frame, rebuilds);
                    Found::Compile
                } else {
                    Found::Cold
                }
            }
        }
    }

    /// Block `k` of `frame`'s unit (the block a bail or code write names).
    pub(crate) fn block(&self, frame: u64, k: usize) -> Option<Rc<DecodedBlock>> {
        match self.pages.get(&frame) {
            Some(Slot::Compiled { blocks, .. }) => blocks.get(k).cloned(),
            _ => None,
        }
    }

    /// Drop `frame`'s unit (its page was written).
    pub(crate) fn invalidate(&mut self, frame: u64) {
        self.release_slot(frame);
    }

    /// Drop every unit (the block cache was replaced or turned off).
    pub(crate) fn clear(&mut self) {
        for frame in self.compiled_frames() {
            self.release_slot(frame);
        }
        self.pages = U64Map::new();
        self.rebuilds = U64Map::new();
        self.table.iter_mut().for_each(|e| *e = 0);
    }

    /// Every unit was compiled for `generation`, the host's current epoch and layout `key`; if
    /// any changed, drop them all (the table too, so no unit continues into a stale one).
    fn check_world(&mut self, generation: u64, key: LayoutKey) {
        let epoch = self.host.epoch();
        if self.generation != generation || self.epoch != epoch || self.key != Some(key) {
            if self.key.is_some() {
                self.stats.resets += 1;
            }
            if self.epoch != epoch {
                // The host dropped its units itself: forget them without releasing.
                self.pages = U64Map::new();
                self.rebuilds = U64Map::new();
                self.table.iter_mut().for_each(|e| *e = 0);
            } else {
                self.clear();
            }
            self.generation = generation;
            self.epoch = epoch;
            self.key = Some(key);
        }
    }

    fn compiled_frames(&self) -> Vec<u64> {
        self.pages
            .keys()
            .into_iter()
            .filter(|frame| matches!(self.pages.get(frame), Some(Slot::Compiled { .. })))
            .collect()
    }
}

/// E4-T40c12: lookups a block of a still-counting page skips: a 64th of the threshold, at most 63
/// (none below a threshold of 128, so small thresholds count every entry exactly).
fn unit_skip(threshold: u32) -> u32 {
    (threshold / 64).min(63)
}

#[cfg(not(feature = "zicsr-stub"))]
impl Machine {
    /// Give the turbo loop a host for compiled page units (`None` turns them off). A page is
    /// compiled after `threshold` block entries; units run in memory based at `base` (0 in the
    /// browser). Every existing unit is dropped.
    pub fn set_page_unit_host(
        &mut self,
        host: Option<Box<dyn PageUnitHost>>,
        threshold: u32,
        base: usize,
    ) {
        if let Some(mut old) = self.page_units.take() {
            old.clear();
        }
        let (_, ram_base, ram_len, _) = self.bus.ram().turbo_jit_addrs();
        self.page_units = host.map(|host| {
            let frames = if host.chains() {
                (ram_len / 4096) as usize
            } else {
                0
            };
            Box::new(PageUnits {
                host,
                threshold: threshold.max(1),
                skip: unit_skip(threshold),
                base,
                pages: U64Map::new(),
                rebuilds: U64Map::new(),
                table: alloc::vec![0; frames],
                base_frame: ram_base >> 12,
                generation: 0,
                epoch: 0,
                key: None,
                stats: PageUnitStats::default(),
            })
        });
    }

    /// Diagnostics for the compiled tier (`None` without a host).
    pub fn page_unit_stats(&self) -> Option<PageUnitStats> {
        self.page_units.as_ref().map(|u| u.stats)
    }

    /// The unit to run for a block entry into `block` at `entry_pc` now, compiling the page if
    /// it just became hot: its handle and blocks, or `None`. Needs the units out of the machine
    /// (`units`), so that compiling can read the block cache.
    pub(crate) fn page_unit_for(
        &mut self,
        units: &mut PageUnits,
        block: &DecodedBlock,
        entry_pc: u64,
    ) -> Option<u32> {
        let frame = block.page_frame;
        let offset = (entry_pc & 0xFFF) as u16;
        let generation = self.block_cache.current_generation();
        // Every chain of units starts at this call: drop them all if what they were compiled under
        // has changed, before any of them runs.
        units.check_world(generation, self.unit_layout_key());
        match units.find(frame, offset, generation) {
            Found::Cold => {
                block.unit_skip.set(units.skip);
                None
            }
            Found::Unit(handle, key) => {
                // The layout can move (a dirty epoch replaces the bitmap; tracking toggles).
                if self.unit_layout_key() != key {
                    units.release_slot(frame);
                    return None;
                }
                Some(handle)
            }
            Found::Compile => {
                let mut layout = self.turbo_layout(units.base)?;
                if !units.table.is_empty() {
                    let addr = (units.table.as_ptr() as usize)
                        .checked_sub(units.base)
                        .and_then(|a| u32::try_from(a).ok());
                    layout.unit_table = addr.map(|addr| crate::turbo_jit::UnitTable {
                        addr,
                        frames: units.table.len() as u32,
                        base_frame: units.base_frame,
                    });
                }
                let blocks = self.block_cache.live_blocks_in_frame(frame);
                let refs: Vec<&DecodedBlock> = blocks.iter().map(|b| &**b).collect();
                let Some(page) = units.host.compile(frame, &refs, &layout) else {
                    units.stats.declined += 1;
                    units.pages.insert(frame, Slot::Counting(0));
                    return None;
                };
                units.stats.compiled += 1;
                if units.host.epoch() != units.epoch {
                    // Compiling made the host drop every other unit (a fresh store): forget them.
                    units.pages = U64Map::new();
                    units.rebuilds = U64Map::new();
                    units.table.iter_mut().for_each(|e| *e = 0);
                    units.epoch = units.host.epoch();
                    units.stats.resets += 1;
                }
                let unit_blocks: Vec<Rc<DecodedBlock>> = page
                    .sources
                    .iter()
                    .map(|&i| Rc::clone(&blocks[i]))
                    .collect();
                // `offsets` is searched, so it is kept sorted; the blocks stay in unit order (the
                // order a unit's exit names them in).
                let mut offsets = page.offsets.clone();
                offsets.sort_unstable();
                let handle = page.handle;
                units.pages.insert(
                    frame,
                    Slot::Compiled {
                        handle,
                        key: self.unit_layout_key(),
                        epoch: units.host.epoch(),
                        generation,
                        offsets,
                        blocks: unit_blocks,
                        misses: 0,
                        rebuilds: units.rebuilds.remove(&frame).unwrap_or(0),
                    },
                );
                if let Some(entry) = units.table_entry(frame) {
                    *entry = handle + 1;
                }
                page.offsets.contains(&offset).then_some(handle)
            }
        }
    }

    /// The [`LayoutKey`] now.
    fn unit_layout_key(&self) -> LayoutKey {
        let (ram, _, _, dirty) = self.bus.ram().turbo_jit_addrs();
        LayoutKey {
            machine: self.hart.regs.turbo_jit_addrs().0,
            ram,
            dirty,
            tracks_code_writes: self.bus.tracks_code_writes(),
        }
    }

    /// Call unit `handle` with `args`, the units out of the machine.
    pub(crate) fn page_unit_call(units: &mut PageUnits, handle: u32, args: &UnitArgs) -> u64 {
        units.host.call(handle, args)
    }
}

/// The `zicsr-stub` build: no turbo loop, so a host is never used.
#[cfg(feature = "zicsr-stub")]
impl Machine {
    pub fn set_page_unit_host(
        &mut self,
        host: Option<Box<dyn PageUnitHost>>,
        threshold: u32,
        base: usize,
    ) {
        let _ = (host, threshold, base);
    }

    pub fn page_unit_stats(&self) -> Option<PageUnitStats> {
        None
    }
}
