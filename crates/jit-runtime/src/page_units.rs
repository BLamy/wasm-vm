//! E4-T40c3: compiled page units natively, under wasmtime.
//!
//! A page unit (`jit_translate::page_unit`) works on the machine's own state through absolute
//! addresses in the wasm memory it runs in. In the browser that memory is the Rust module's, where
//! the machine already lives. Natively the machine lives in the process heap, so:
//!
//! * [`Arena`] is a global allocator that serves allocations from one reserved region while a
//!   thread has it switched on ([`in_arena`]). A host builds its machine (and anything that
//!   reallocates a unit-visible buffer) inside [`in_arena`], so everything a unit touches lies in
//!   the region. Arena blocks are never reused: freeing one leaks it.
//! * [`WasmtimePageUnits`] runs units in a wasmtime memory whose base *is* the arena (a memory
//!   creator hands wasmtime the region; a provider module defines the memory, since a host
//!   `Memory::new` does not go through the creator), so a unit's addresses are offsets from the
//!   arena base and the module bytes are the browser's.
//!
//! The binary that uses this declares `#[global_allocator] static A: Arena = Arena;`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use jit_translate::page_unit::compile_page;
use wasm_vm_core::dispatch::DecodedBlock;
use wasm_vm_core::turbo_jit::TurboLayout;
use wasm_vm_core::turbo_units::{CompiledPage, PageUnitHost, UnitArgs};
use wasmtime::{
    Config, Engine, Instance, LinearMemory, Memory, MemoryCreator, MemoryType, Module, Store,
    Table, TypedFunc,
};

/// The arena's size: guest RAM and the rest of a machine must fit (a wasm32 memory is at most
/// 4 GiB).
pub const ARENA_BYTES: usize = 0xF000_0000;

static ARENA_BASE: AtomicUsize = AtomicUsize::new(0);
static ARENA_NEXT: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
}

/// The arena's base address (reserved on first use).
pub fn arena_base() -> usize {
    let base = ARENA_BASE.load(Ordering::Acquire);
    if base != 0 {
        return base;
    }
    let layout = Layout::from_size_align(ARENA_BYTES, 1 << 16).expect("arena layout");
    // SAFETY: a non-zero-size layout. The system allocator reserves the region lazily.
    let fresh = unsafe { System.alloc(layout) } as usize;
    assert_ne!(fresh, 0, "the page-unit arena could not be reserved");
    match ARENA_BASE.compare_exchange(0, fresh, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => fresh,
        Err(won) => {
            // SAFETY: allocated just above with this layout and never handed out.
            unsafe { System.dealloc(fresh as *mut u8, layout) };
            won
        }
    }
}

fn owns(p: *mut u8) -> bool {
    let base = ARENA_BASE.load(Ordering::Acquire);
    base != 0 && (p as usize) >= base && (p as usize) < base + ARENA_BYTES
}

fn on() -> bool {
    ON.try_with(Cell::get).unwrap_or(false)
}

fn bump(layout: Layout) -> *mut u8 {
    let base = arena_base();
    let mut cur = ARENA_NEXT.load(Ordering::Relaxed);
    loop {
        let start = (base + cur).next_multiple_of(layout.align()) - base;
        let end = start + layout.size();
        if end > ARENA_BYTES {
            return core::ptr::null_mut();
        }
        match ARENA_NEXT.compare_exchange_weak(cur, end, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return (base + start) as *mut u8,
            Err(now) => cur = now,
        }
    }
}

/// Run `f` with this thread's allocations served from the arena.
pub fn in_arena<T>(f: impl FnOnce() -> T) -> T {
    arena_base();
    let was = on();
    ON.with(|c| c.set(true));
    let out = f();
    ON.with(|c| c.set(was));
    out
}

/// The global allocator (see the module docs).
pub struct Arena;

// SAFETY: arena blocks are disjoint, aligned as requested and never reused; everything else is
// the system allocator's.
unsafe impl GlobalAlloc for Arena {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if on() {
            bump(layout)
        } else {
            // SAFETY: forwarded unchanged.
            unsafe { System.alloc(layout) }
        }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if on() {
            // Arena memory is never reused, so it is still zero.
            bump(layout)
        } else {
            // SAFETY: forwarded unchanged.
            unsafe { System.alloc_zeroed(layout) }
        }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        if !owns(p) {
            // SAFETY: a system block, forwarded unchanged.
            unsafe { System.dealloc(p, layout) }
        }
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if !owns(p) && !on() {
            // SAFETY: a system block, forwarded unchanged.
            return unsafe { System.realloc(p, layout, new_size) };
        }
        let Ok(new_layout) = Layout::from_size_align(new_size, layout.align()) else {
            return core::ptr::null_mut();
        };
        // SAFETY: `self.alloc` with a valid layout.
        let q = unsafe { self.alloc(new_layout) };
        if !q.is_null() {
            // SAFETY: both blocks hold at least the copied length and do not overlap.
            unsafe { core::ptr::copy_nonoverlapping(p, q, layout.size().min(new_size)) };
            // SAFETY: `p` was allocated by this allocator with `layout`.
            unsafe { self.dealloc(p, layout) };
        }
        q
    }
}

struct ArenaMemory;

// SAFETY: the arena is never released and never changes size.
unsafe impl LinearMemory for ArenaMemory {
    fn byte_size(&self) -> usize {
        ARENA_BYTES
    }
    fn byte_capacity(&self) -> usize {
        ARENA_BYTES
    }
    fn grow_to(&mut self, new_size: usize) -> wasmtime::Result<()> {
        anyhow::ensure!(new_size <= ARENA_BYTES, "the page-unit arena does not grow");
        Ok(())
    }
    fn as_ptr(&self) -> *mut u8 {
        arena_base() as *mut u8
    }
}

struct ArenaCreator;

// SAFETY: see `ArenaMemory`. No guard region is promised; the engine is configured with none, so
// every access is bounds-checked against the arena size.
unsafe impl MemoryCreator for ArenaCreator {
    fn new_memory(
        &self,
        _ty: MemoryType,
        _minimum: usize,
        _maximum: Option<usize>,
        _reserved: Option<usize>,
        _guard: usize,
    ) -> Result<Box<dyn LinearMemory>, String> {
        Ok(Box::new(ArenaMemory))
    }
}

type RunFn = TypedFunc<(i32, i64, i64, i64, i64, i64, i64, i64, i64, i32), i64>;

/// Page units under wasmtime, in the arena (see the module docs).
pub struct WasmtimePageUnits {
    engine: Engine,
    store: Store<()>,
    memory: Memory,
    table: Table,
    units: Vec<Option<RunFn>>,
    free: Vec<u32>,
    /// Instances in `store` (a store never frees one), and how many times it was replaced.
    instances: usize,
    epoch: u64,
    /// Instances a store may reach before it is replaced.
    store_limit: usize,
}

/// A wasmtime store holds at most 10,000 instances; before that, every unit is dropped and a fresh
/// store takes over (the machine compiles its hot pages again).
const STORE_INSTANCES: usize = 9_000;

fn arena_store(engine: &Engine) -> anyhow::Result<(Store<()>, Memory, Table)> {
    let mut store = Store::new(engine, ());
    let pages = u32::try_from(ARENA_BYTES >> 16)?;
    let mut provider = wasm_emit::ModuleBuilder::new();
    let index = provider.add_memory(wasm_emit::MemType {
        limits: wasm_emit::Limits::bounded(pages, pages),
    });
    provider.export("mem", wasm_emit::ExportKind::Memory, index);
    // E4-T40c6: the table units call each other through (`env.table`); unit `h`'s run is entry `h`.
    let table = provider.add_table(wasm_emit::TableType {
        elem: wasm_emit::RefType::FuncRef,
        limits: wasm_emit::Limits::new(0),
    });
    provider.export("table", wasm_emit::ExportKind::Table, table);
    let provider = Module::new(engine, provider.finish())?;
    let provider = Instance::new(&mut store, &provider, &[])?;
    let memory = provider
        .get_memory(&mut store, "mem")
        .ok_or_else(|| anyhow::anyhow!("provider exports no memory"))?;
    anyhow::ensure!(
        memory.data_ptr(&store) as usize == arena_base(),
        "the units' memory is not the arena"
    );
    let table = provider
        .get_table(&mut store, "table")
        .ok_or_else(|| anyhow::anyhow!("provider exports no table"))?;
    Ok((store, memory, table))
}

impl WasmtimePageUnits {
    pub fn new() -> anyhow::Result<Self> {
        let mut config = Config::new();
        config.with_host_memory(Arc::new(ArenaCreator));
        config.memory_reservation(0);
        config.memory_guard_size(0);
        config.memory_reservation_for_growth(0);
        config.memory_init_cow(false);
        // Units are large straight-line functions compiled once per hot page; natively the
        // optimizer's time dominates a run, and the code it would improve is not what is measured.
        config.cranelift_opt_level(wasmtime::OptLevel::None);
        // E4-T40c6: a unit continues in another page's unit with `return_call_indirect`.
        config.wasm_tail_call(true);
        let engine = Engine::new(&config)?;
        let (store, memory, table) = arena_store(&engine)?;
        Ok(WasmtimePageUnits {
            engine,
            store,
            memory,
            table,
            units: Vec::new(),
            free: Vec::new(),
            instances: 1,
            epoch: 0,
            store_limit: STORE_INSTANCES,
        })
    }

    /// Replace the store once it holds `limit` instances (at least 2) instead of the default:
    /// for tests of the epoch change that follows.
    pub fn with_store_limit(mut self, limit: usize) -> Self {
        self.store_limit = limit.clamp(2, STORE_INSTANCES);
        self
    }

    /// The memory base units run at (pass to `Machine::set_page_unit_host`).
    pub fn base(&self) -> usize {
        arena_base()
    }
}

impl PageUnitHost for WasmtimePageUnits {
    fn compile(
        &mut self,
        frame: u64,
        blocks: &[&DecodedBlock],
        layout: &TurboLayout,
    ) -> Option<CompiledPage> {
        let unit = compile_page(frame, blocks, layout)?;
        if self.instances >= self.store_limit {
            let (store, memory, table) = arena_store(&self.engine).expect("a fresh unit store");
            self.store = store;
            self.memory = memory;
            self.table = table;
            self.units.clear();
            self.free.clear();
            self.instances = 1;
            self.epoch += 1;
        }
        self.instances += 1;
        let module = Module::new(&self.engine, &unit.wasm).expect("a page unit compiles");
        // A unit that may continue in others imports the table as well as the memory.
        let imports: Vec<wasmtime::Extern> = if module.imports().len() == 2 {
            vec![self.memory.into(), self.table.into()]
        } else {
            vec![self.memory.into()]
        };
        let instance =
            Instance::new(&mut self.store, &module, &imports).expect("a page unit instantiates");
        let func = instance
            .get_func(&mut self.store, "run")
            .expect("a page unit exports run");
        let run: RunFn = func.typed(&self.store).expect("run has the unit signature");
        let handle = match self.free.pop() {
            Some(h) => {
                self.units[h as usize] = Some(run);
                h
            }
            None => {
                self.units.push(Some(run));
                (self.units.len() - 1) as u32
            }
        };
        // Entry `handle` of the table is this unit's run (other units call it there).
        let size = self.table.size(&self.store);
        if u64::from(handle) >= size {
            self.table
                .grow(
                    &mut self.store,
                    u64::from(handle) + 1 - size,
                    wasmtime::Ref::Func(None),
                )
                .expect("the unit table grows");
        }
        self.table
            .set(
                &mut self.store,
                u64::from(handle),
                wasmtime::Ref::Func(Some(func)),
            )
            .expect("a unit enters the table");
        Some(CompiledPage {
            handle,
            offsets: unit.offsets,
            sources: unit.sources,
        })
    }

    fn call(&mut self, handle: u32, args: &UnitArgs) -> u64 {
        let run = self.units[handle as usize]
            .as_ref()
            .expect("a live unit handle");
        run.call(
            &mut self.store,
            (
                args.entry_offset as i32,
                args.budget as i64,
                args.horizon as i64,
                args.inputs.load_ctx as i64,
                args.inputs.store_ctx as i64,
                args.inputs.pmp_rev as i64,
                args.inputs.fetch_ctx as i64,
                0,
                0,
                0,
            ),
        )
        .expect("a page unit does not trap") as u64
    }

    fn release(&mut self, handle: u32) {
        self.units[handle as usize] = None;
        self.free.push(handle);
    }

    fn epoch(&self) -> u64 {
        self.epoch
    }

    fn chains(&self) -> bool {
        true
    }
}
