//! E4-T40c2 — compiled page units against the interpreter.
//!
//! Two identical machines run one guest program. At a block boundary in the program's code page,
//! machine B does the turbo loop's block entry (`turbo_unit_entry`), compiles the page's cached
//! blocks with `page_unit::compile_page` and calls the unit under wasmtime; machine A interprets
//! exactly the instructions the unit reported retired (`run(retired)`). Then registers, PC, all of
//! RAM and the TLB hit count must be identical, and at the end of the program so must the set of
//! RAM pages marked dirty.
//!
//! The unit runs on machine B's own state in place. To make that possible natively, every
//! allocation of machine B is served from one arena (a global allocator switched on per thread
//! while the machine is built), and the wasm memory the unit imports *is* that arena: a unit's
//! addresses are offsets from the arena base, as in the browser they are offsets from the start of
//! the Rust module's memory. The module bytes under test are the ones the browser would run.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use jit_translate::page_unit::{PageUnit, compile_page};
use wasm_vm_core::Machine;
use wasm_vm_core::turbo_jit::{UNIT_BAIL, UNIT_BOUNDARY, UNIT_CODE_WRITE, UnitExit};
use wasmtime::{
    Config, Engine, Instance, LinearMemory, Memory, MemoryCreator, MemoryType, Module, Store,
    TypedFunc,
};

// ── the arena ────────────────────────────────────────────────────────────────────────────────

const ARENA_BYTES: usize = 1 << 31;

struct Arena;

static ARENA_BASE: AtomicUsize = AtomicUsize::new(0);
static ARENA_NEXT: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static IN_ARENA: Cell<bool> = const { Cell::new(false) };
}

fn arena_base() -> usize {
    let base = ARENA_BASE.load(Ordering::Acquire);
    if base != 0 {
        return base;
    }
    let layout = Layout::from_size_align(ARENA_BYTES, 1 << 16).unwrap();
    // SAFETY: a non-zero-size layout.
    let fresh = unsafe { System.alloc(layout) } as usize;
    assert_ne!(fresh, 0, "arena reservation failed");
    match ARENA_BASE.compare_exchange(0, fresh, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => fresh,
        Err(won) => {
            // SAFETY: allocated above with this layout and never handed out.
            unsafe { System.dealloc(fresh as *mut u8, layout) };
            won
        }
    }
}

fn in_arena(p: *mut u8) -> bool {
    let base = ARENA_BASE.load(Ordering::Acquire);
    base != 0 && (p as usize) >= base && (p as usize) < base + ARENA_BYTES
}

fn arena_on() -> bool {
    IN_ARENA.try_with(Cell::get).unwrap_or(false)
}

unsafe fn bump(layout: Layout) -> *mut u8 {
    let base = arena_base();
    let mut cur = ARENA_NEXT.load(Ordering::Relaxed);
    loop {
        let start = (base + cur).next_multiple_of(layout.align()) - base;
        let end = start + layout.size();
        assert!(end <= ARENA_BYTES, "arena exhausted");
        match ARENA_NEXT.compare_exchange_weak(cur, end, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return (base + start) as *mut u8,
            Err(now) => cur = now,
        }
    }
}

// SAFETY: arena blocks are disjoint and never reused (freeing one leaks it); everything else is
// the system allocator's.
unsafe impl GlobalAlloc for Arena {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if arena_on() {
            unsafe { bump(layout) }
        } else {
            unsafe { System.alloc(layout) }
        }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if arena_on() {
            // Never-used arena memory is zero.
            unsafe { bump(layout) }
        } else {
            unsafe { System.alloc_zeroed(layout) }
        }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        if !in_arena(p) {
            unsafe { System.dealloc(p, layout) }
        }
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if !in_arena(p) && !arena_on() {
            return unsafe { System.realloc(p, layout, new_size) };
        }
        let new_layout = Layout::from_size_align(new_size, layout.align()).unwrap();
        let q = unsafe { self.alloc(new_layout) };
        if !q.is_null() {
            unsafe { std::ptr::copy_nonoverlapping(p, q, layout.size().min(new_size)) };
            unsafe { self.dealloc(p, layout) };
        }
        q
    }
}

#[global_allocator]
static GLOBAL: Arena = Arena;

fn with_arena<T>(f: impl FnOnce() -> T) -> T {
    arena_base();
    IN_ARENA.with(|c| c.set(true));
    let out = f();
    IN_ARENA.with(|c| c.set(false));
    out
}

// ── wasmtime over the arena ──────────────────────────────────────────────────────────────────

struct ArenaMemory;

// SAFETY: the arena outlives every store (it is never released), and its size never changes.
unsafe impl LinearMemory for ArenaMemory {
    fn byte_size(&self) -> usize {
        ARENA_BYTES
    }
    fn byte_capacity(&self) -> usize {
        ARENA_BYTES
    }
    fn grow_to(&mut self, new_size: usize) -> wasmtime::Result<()> {
        anyhow::ensure!(new_size <= ARENA_BYTES, "the arena does not grow");
        Ok(())
    }
    fn as_ptr(&self) -> *mut u8 {
        arena_base() as *mut u8
    }
}

struct ArenaCreator;

// SAFETY: see `ArenaMemory`; no guard region is promised (the engine is configured with none,
// so every access is bounds-checked against the arena size).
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

fn engine() -> &'static Engine {
    static E: OnceLock<Engine> = OnceLock::new();
    E.get_or_init(|| {
        let mut c = Config::new();
        c.with_host_memory(Arc::new(ArenaCreator));
        c.memory_reservation(0);
        c.memory_guard_size(0);
        c.memory_reservation_for_growth(0);
        c.memory_init_cow(false);
        Engine::new(&c).expect("engine")
    })
}

type RunFn = TypedFunc<(i32, i64, i64, i64, i64, i64, i64, i64, i64, i32), i64>;

struct Unit {
    store: Store<()>,
    run: RunFn,
    unit: PageUnit,
}

fn instantiate(unit: PageUnit) -> Unit {
    wasmparser::Validator::new()
        .validate_all(&unit.wasm)
        .expect("a valid module");
    let e = engine();
    let module = Module::new(e, &unit.wasm).expect("compiles");
    let mut store = Store::new(e, ());
    // A host `Memory::new` does not go through the engine's memory creator; a memory a module
    // defines does. So a provider module defines the arena memory and exports it.
    let pages = (ARENA_BYTES >> 16) as u32;
    let mut provider = wasm_emit::ModuleBuilder::new();
    let mem_index = provider.add_memory(wasm_emit::MemType {
        limits: wasm_emit::Limits::bounded(pages, pages),
    });
    provider.export("mem", wasm_emit::ExportKind::Memory, mem_index);
    let provider = Module::new(e, provider.finish()).expect("provider");
    let provider = Instance::new(&mut store, &provider, &[]).expect("provider instance");
    let mem: Memory = provider.get_memory(&mut store, "mem").expect("mem");
    assert_eq!(
        mem.data_ptr(&store) as usize,
        arena_base(),
        "the unit's memory is the arena"
    );
    let inst = Instance::new(&mut store, &module, &[mem.into()]).expect("instance");
    let run = inst.get_typed_func(&mut store, "run").expect("run");
    Unit { store, run, unit }
}

// ── an assembler ─────────────────────────────────────────────────────────────────────────────

fn i_type(imm: i32, rs1: u32, f3: u32, rd: u32, op: u32) -> u32 {
    (((imm as u32) & 0xFFF) << 20) | (rs1 << 15) | (f3 << 12) | (rd << 7) | op
}
fn s_type(imm: i32, rs2: u32, rs1: u32, f3: u32) -> u32 {
    let iu = (imm as u32) & 0xFFF;
    ((iu >> 5) << 25) | (rs2 << 20) | (rs1 << 15) | (f3 << 12) | ((iu & 0x1F) << 7) | 0x23
}
fn b_type(off: i32, rs2: u32, rs1: u32, f3: u32) -> u32 {
    let o = off as u32;
    (((o >> 12) & 1) << 31)
        | (((o >> 5) & 0x3F) << 25)
        | (rs2 << 20)
        | (rs1 << 15)
        | (f3 << 12)
        | (((o >> 1) & 0xF) << 8)
        | (((o >> 11) & 1) << 7)
        | 0x63
}
fn j_type(off: i32, rd: u32) -> u32 {
    let o = off as u32;
    (((o >> 20) & 1) << 31)
        | (((o >> 1) & 0x3FF) << 21)
        | (((o >> 11) & 1) << 20)
        | (((o >> 12) & 0xFF) << 12)
        | (rd << 7)
        | 0x6F
}
fn r_type(f7: u32, rs2: u32, rs1: u32, f3: u32, rd: u32, op: u32) -> u32 {
    (f7 << 25) | (rs2 << 20) | (rs1 << 15) | (f3 << 12) | (rd << 7) | op
}
fn csrw(csr: u32, rs1: u32) -> u32 {
    (csr << 20) | (rs1 << 15) | (1 << 12) | 0x73
}
const MRET: u32 = 0x3020_0073;
const SFENCE_VMA: u32 = 0x1200_0073;
const FENCE: u32 = 0x0ff0_000f;
const CSRR_CYCLE_X9: u32 = (0xC00 << 20) | (2 << 12) | (9 << 7) | 0x73;

/// A program image: little-endian parcels at increasing addresses.
#[derive(Default)]
struct Asm {
    bytes: Vec<u8>,
}
impl Asm {
    fn here(&self) -> i32 {
        self.bytes.len() as i32
    }
    fn w(&mut self, insn: u32) {
        self.bytes.extend_from_slice(&insn.to_le_bytes());
    }
    fn h(&mut self, parcel: u16) {
        self.bytes.extend_from_slice(&parcel.to_le_bytes());
    }
    fn patch(&mut self, at: i32, insn: u32) {
        self.bytes[at as usize..at as usize + 4].copy_from_slice(&insn.to_le_bytes());
    }
}

// ── a deterministic generator ────────────────────────────────────────────────────────────────

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn chance(&mut self, pct: u64) -> bool {
        self.below(100) < pct
    }
}

// ── the guest ────────────────────────────────────────────────────────────────────────────────

const RAM_BYTES: usize = 1 << 20;
const DRAM: u64 = 0x8000_0000;
const STUB: u64 = DRAM;
const TRAP: u64 = DRAM + 0x800;
const CODE: u64 = DRAM + 0x1_0000;
/// Where a program leaves its page: `j .` there.
const OUT: u64 = DRAM + 0x1_1000;
const DATA: u64 = DRAM + 0x2_0000;
const DATA_PAGES: u64 = 4;
const ROOT: u64 = DRAM + 0x3_0000;
/// A second virtual window onto all of RAM (Sv39 gigapage), for an aliased code mapping.
const ALIAS_DELTA: u64 = 0x4000_0000;

/// Registers a program uses: x1..=x15 random operands, x20..=x23 data-page bases, x24 a base in
/// the code page, x30 the link register of in-page calls, x31 the loop counter.
const DATA_BASE: [u32; 4] = [20, 21, 22, 23];
const CODE_BASE: u32 = 24;
const LINK: u32 = 30;
const COUNTER: u32 = 31;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    /// M-mode, bare: identity fast entries (no hits counted).
    Machine,
    /// S-mode under Sv39 (translated fast entries; every hit counts).
    Supervisor,
    /// S-mode, the code page entered through the alias window.
    SupervisorAlias,
}

struct Program {
    code: Vec<u8>,
    /// Page offset of the loop head.
    head: u64,
}

fn gen_program(rng: &mut Rng, features: &Features) -> Program {
    let mut a = Asm::default();
    let head = a.here();
    let mut pending_calls: Vec<i32> = Vec::new();
    let segments = 3 + rng.below(8);
    for _ in 0..segments {
        // Optionally branch over the segment.
        let skip = rng.chance(40).then(|| {
            let at = a.here();
            a.w(0);
            at
        });
        let n = 1 + rng.below(9);
        for _ in 0..n {
            gen_op(rng, &mut a, features);
        }
        if rng.chance(20) {
            pending_calls.push(a.here());
            a.w(0); // jal LINK, <subroutine>
        }
        if let Some(at) = skip {
            let off = a.here() - at;
            let (rs1, rs2) = (rng.below(16) as u32, rng.below(16) as u32);
            let f3 = [0, 1, 4, 5, 6, 7][rng.below(6) as usize];
            a.patch(at, b_type(off, rs2, rs1, f3));
        }
    }
    // addi counter, counter, -1; bne counter, x0, head; j OUT
    a.w(i_type(-1, COUNTER, 0, COUNTER, 0x13));
    let back = head - a.here();
    a.w(b_type(back, 0, COUNTER, 1));
    let out = (OUT - CODE) as i32 - a.here();
    a.w(j_type(out, 0));
    // Subroutines: a few ops and `jalr x0, 0(LINK)`.
    for call in pending_calls {
        let target = a.here() - call;
        a.patch(call, j_type(target, LINK));
        for _ in 0..1 + rng.below(4) {
            gen_op(rng, &mut a, features);
        }
        a.w(i_type(0, LINK, 0, 0, 0x67));
    }
    assert!(
        a.bytes.len() <= 0xE00,
        "program spills into the code page's data area"
    );
    Program {
        code: a.bytes,
        head: head as u64,
    }
}

struct Features {
    /// Stores into the code page (its data area past 0xE00): the code filter flags them.
    smc: bool,
    /// `sfence.vma` in the loop (a TLB flush between unit calls).
    sfence: bool,
    /// Ops the unit does not compile (a fence, a counter read) and misaligned accesses.
    slow: bool,
}

fn rd(rng: &mut Rng) -> u32 {
    // x0 sometimes: its writes vanish.
    if rng.chance(5) {
        0
    } else {
        1 + rng.below(15) as u32
    }
}
fn rs(rng: &mut Rng) -> u32 {
    rng.below(16) as u32
}

fn gen_op(rng: &mut Rng, a: &mut Asm, f: &Features) {
    let roll = rng.below(100);
    if roll < 8 {
        // Compressed: c.addi rd, imm / c.mv rd, rs2 / c.add rd, rs2.
        let rd = 1 + rng.below(15) as u16;
        let rs2 = 1 + rng.below(15) as u16;
        let imm = (rng.below(64) as u16) & 0x3F;
        let parcel = match rng.below(3) {
            0 => ((imm >> 5) << 12) | (rd << 7) | ((imm & 0x1F) << 2) | 0b01,
            1 => (0b1000 << 12) | (rd << 7) | (rs2 << 2) | 0b10,
            _ => (0b1001 << 12) | (rd << 7) | (rs2 << 2) | 0b10,
        };
        a.h(parcel);
        return;
    }
    if roll < 30 {
        // E4-T40c9: an AMO (word or doubleword) at a data-page base, any of the nine ops.
        if rng.chance(20) {
            let funct5 =
                [0x00, 0x01, 0x04, 0x08, 0x0C, 0x10, 0x14, 0x18, 0x1C][rng.below(9) as usize];
            let f3 = if rng.chance(50) { 2 } else { 3 };
            let ordering = rng.below(4) as u32; // aq/rl
            let base = DATA_BASE[rng.below(4) as usize];
            a.w((funct5 << 27)
                | (ordering << 25)
                | (rs(rng) << 20)
                | (base << 15)
                | (f3 << 12)
                | (rd(rng) << 7)
                | 0x2F);
            return;
        }
        // Loads and stores, mostly aligned, into the data pages (or the code page's data area).
        let store = rng.chance(45);
        let (width, f3) = [(8, 3), (4, 2), (2, 1), (1, 0)][rng.below(4) as usize];
        let mut base = DATA_BASE[rng.below(4) as usize];
        // The base points 2048 bytes into its page, so the 12-bit offset spans the page.
        let mut imm = (rng.below(4096 - width) as i32 - 2048) & !(width as i32 - 1);
        if f.smc && store && rng.chance(15) {
            base = CODE_BASE;
            imm = 0xE00 - 2048 + (rng.below(0x1F0 / width) as i32) * width as i32;
        }
        if f.slow && rng.chance(4) && width > 1 {
            imm |= 1; // misaligned
        }
        if store {
            a.w(s_type(imm, rs(rng), base, f3));
        } else {
            let f3 = if !store && width < 8 && rng.chance(40) {
                f3 | 4
            } else {
                f3
            }; // unsigned forms
            a.w(i_type(imm, base, f3, rd(rng), 0x03));
        }
        return;
    }
    if f.slow && roll < 33 {
        a.w(if rng.chance(50) { FENCE } else { CSRR_CYCLE_X9 });
        return;
    }
    if f.sfence && roll < 35 {
        a.w(SFENCE_VMA);
        return;
    }
    let (d, s1, s2) = (rd(rng), rs(rng), rs(rng));
    let imm = (rng.next() as i32) >> 20;
    let insn = match rng.below(14) {
        // OP-IMM
        0 => i_type(imm, s1, [0, 2, 3, 4, 6, 7][rng.below(6) as usize], d, 0x13),
        1 => i_type(rng.below(64) as i32, s1, 1, d, 0x13),
        2 => i_type(
            rng.below(64) as i32 | if rng.chance(50) { 0x400 } else { 0 },
            s1,
            5,
            d,
            0x13,
        ),
        // OP-IMM-32
        3 => i_type(imm, s1, 0, d, 0x1B),
        4 => i_type(rng.below(32) as i32, s1, 1, d, 0x1B),
        5 => i_type(
            rng.below(32) as i32 | if rng.chance(50) { 0x400 } else { 0 },
            s1,
            5,
            d,
            0x1B,
        ),
        // OP
        6 | 7 => {
            let (f7, f3) = [
                (0, 0),
                (0x20, 0),
                (0, 1),
                (0, 2),
                (0, 3),
                (0, 4),
                (0, 5),
                (0x20, 5),
                (0, 6),
                (0, 7),
            ][rng.below(10) as usize];
            r_type(f7, s2, s1, f3, d, 0x33)
        }
        // OP-32
        8 => {
            let (f7, f3) = [(0, 0), (0x20, 0), (0, 1), (0, 5), (0x20, 5)][rng.below(5) as usize];
            r_type(f7, s2, s1, f3, d, 0x3B)
        }
        // M
        9 | 10 => r_type(1, s2, s1, rng.below(8) as u32, d, 0x33),
        11 => r_type(1, s2, s1, [0, 4, 5, 6, 7][rng.below(5) as usize], d, 0x3B),
        // LUI / AUIPC
        12 => ((rng.next() as u32) & 0xFFFF_F000) | (d << 7) | 0x37,
        _ => ((rng.next() as u32) & 0xFFFF_F000) | (d << 7) | 0x17,
    };
    a.w(insn);
}

/// Values that exercise the corner cases: zero, ±1, the 32- and 64-bit minimums, random.
fn operand(rng: &mut Rng) -> u64 {
    match rng.below(8) {
        0 => 0,
        1 => u64::MAX,
        2 => 1,
        3 => i64::MIN as u64,
        4 => i32::MIN as i64 as u64,
        5 => 0xFFFF_FFFF,
        _ => rng.next(),
    }
}

fn build(prog: &Program, mode: Mode, seed: u64, iterations: u64) -> Box<Machine> {
    let mut m = with_arena(|| Box::new(Machine::new(RAM_BYTES)));
    m.set_block_cache(true);
    m.set_interrupt_batching(true);
    let mut rng = Rng(seed | 1);
    // Data pages: random bytes.
    let mut data = vec![0u8; (DATA_PAGES * 4096) as usize];
    for b in data.iter_mut() {
        *b = rng.next() as u8;
    }
    m.load_blob(DATA, &data).unwrap();
    // OUT: `j .`; TRAP: `j .`. (Before the code: a program longer than a page overwrites OUT.)
    m.load_blob(OUT, &j_type(0, 0).to_le_bytes()).unwrap();
    m.load_blob(TRAP, &j_type(0, 0).to_le_bytes()).unwrap();
    m.load_blob(CODE, &prog.code).unwrap();
    // Sv39 root: identity gigapage over DRAM, and the alias window. V R W X A D.
    let pte = ((DRAM >> 12) << 10) | 0xCF;
    m.load_blob(ROOT + 8 * (DRAM >> 30), &pte.to_le_bytes())
        .unwrap();
    m.load_blob(ROOT + 8 * (ALIAS_DELTA >> 30), &pte.to_le_bytes())
        .unwrap();
    let delta = if mode == Mode::SupervisorAlias {
        ALIAS_DELTA.wrapping_sub(DRAM)
    } else {
        0
    };
    let entry = (CODE + prog.head).wrapping_add(delta);
    // The stub: mtvec, stvec, then either mret into S-mode under Sv39 or a jump in M-mode.
    let mut stub = Asm::default();
    stub.w(csrw(0x305, 8));
    stub.w(csrw(0x105, 8));
    // PMP: one NAPOT region over everything, RWX, so S-mode may fetch and access RAM.
    stub.w(csrw(0x3B0, 10));
    stub.w(csrw(0x3A0, 11));
    if mode == Mode::Machine {
        stub.w(i_type(0, 7, 0, 0, 0x67)); // jalr x0, 0(x7)
    } else {
        stub.w(csrw(0x180, 5));
        stub.w(csrw(0x300, 6));
        stub.w(csrw(0x341, 7));
        stub.w(SFENCE_VMA);
        stub.w(MRET);
    }
    m.load_blob(STUB, &stub.bytes).unwrap();
    {
        let r = &mut m.hart_mut().regs;
        r.write(5, (8 << 60) | (ROOT >> 12));
        r.write(6, 1 << 11); // MPP = S
        r.write(7, entry);
        r.write(8, TRAP);
        r.write(10, u64::MAX >> 10);
        r.write(11, 0x1F);
        r.pc = STUB;
    }
    while m.hart().regs.pc != entry {
        m.run(1);
    }
    let r = &mut m.hart_mut().regs;
    for x in 1..=15 {
        r.write(x, operand(&mut rng));
    }
    for (k, &x) in DATA_BASE.iter().enumerate() {
        r.write(x as u8, (DATA + 4096 * k as u64 + 2048).wrapping_add(delta));
    }
    r.write(CODE_BASE as u8, (CODE + 2048).wrapping_add(delta));
    r.write(LINK as u8, 0);
    r.write(COUNTER as u8, iterations);
    // Start from an empty dirty set, so the stores of the run are what marks pages.
    // (The epoch allocates a fresh bitmap, which a unit then marks: it must be in the arena.)
    with_arena(|| {
        let ram = m.bus_mut().ram_mut();
        ram.begin_dirty_epoch().unwrap();
        ram.finish_dirty_epoch(true).unwrap();
    });
    m
}

fn ram(m: &mut Machine) -> &[u8] {
    m.bus_mut().ram().as_bytes()
}

/// Compare the two machines; returns the number of RAM pages marked dirty (on both).
fn assert_same(a: &mut Machine, b: &mut Machine, at: &str) -> usize {
    let regs = |m: &Machine| (0..32u8).map(|r| m.hart().regs.read(r)).collect::<Vec<_>>();
    assert_eq!(regs(a), regs(b), "{at}: registers");
    assert_eq!(a.hart().regs.pc, b.hart().regs.pc, "{at}: PC");
    assert_eq!(a.hart().tlb.hits(), b.hart().tlb.hits(), "{at}: TLB hits");
    // The dirty sets: frozen on both, compared, and merged back (a failed publication), in the
    // arena so the fresh bitmap stays where a unit can mark it.
    let dirty = with_arena(|| {
        for m in [&mut *a, &mut *b] {
            m.bus_mut().ram_mut().begin_dirty_epoch().unwrap();
        }
        let dirty = a.bus_mut().ram().pending_dirty_pages().unwrap();
        let pages = a.bus_mut().ram().page_count();
        for page in 0..pages {
            assert_eq!(
                a.bus_mut().ram().pending_page(page).is_some(),
                b.bus_mut().ram().pending_page(page).is_some(),
                "{at}: dirty bit of page {page}"
            );
        }
        for m in [&mut *a, &mut *b] {
            m.bus_mut().ram_mut().finish_dirty_epoch(false).unwrap();
        }
        dirty
    });
    let (ra, rb) = (ram(a).to_vec(), ram(b));
    if ra != rb {
        let first = ra.iter().zip(rb).position(|(x, y)| x != y).unwrap();
        panic!("{at}: RAM differs first at {:#x}", DRAM + first as u64);
    }
    dirty
}

#[derive(Default, Debug)]
struct Tally {
    calls: u64,
    retired: u64,
    exits: [u64; 3],
    max_retired: u64,
    uncompiled_entries: u64,
    /// Bit `k`: a unit ran in code page `CODE + k * 4096`.
    pages_seen: u64,
    dirty_pages: u64,
    code_page_flushes: u64,
}

/// Run one scenario: the program on machines A (interpreter) and B (units), comparing after every
/// unit call. Returns what the units did.
fn scenario(
    seed: u64,
    mode: Mode,
    features: Features,
    budget: impl Fn(&mut Rng) -> u64,
    horizon: impl Fn(&mut Rng) -> u64,
) -> Tally {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let prog = gen_program(&mut rng, &features);
    let iterations = 20 + rng.below(40);
    let mut a = build(&prog, mode, seed, iterations);
    let mut b = build(&prog, mode, seed, iterations);
    let delta = if mode == Mode::SupervisorAlias {
        ALIAS_DELTA.wrapping_sub(DRAM)
    } else {
        0
    };
    let out = OUT.wrapping_add(delta);
    drive(
        &mut a,
        &mut b,
        out,
        &format!("seed {seed} {mode:?}"),
        &mut rng,
        budget,
        horizon,
    )
}

/// Run machines A (interpreter) and B (units) to `out` (or the trap handler), calling a unit at
/// every block boundary B reaches and interpreting one instruction on both otherwise.
fn drive(
    a: &mut Machine,
    b: &mut Machine,
    out: u64,
    label: &str,
    rng: &mut Rng,
    budget: impl Fn(&mut Rng) -> u64,
    horizon: impl Fn(&mut Rng) -> u64,
) -> Tally {
    let seed = label;
    let _ = assert_same(a, b, "after setup");
    let base = arena_base();
    let mut tally = Tally::default();
    let mut guard = 0u64;
    loop {
        guard += 1;
        assert!(guard < 50_000_000, "{seed}: no end");
        let pc = b.hart().regs.pc;
        if pc == out || pc == TRAP {
            break;
        }
        let boundary = b.turbo_unit_boundary();
        assert_eq!(
            boundary,
            a.turbo_unit_boundary(),
            "{seed}: boundary at {pc:#x}"
        );
        if !boundary {
            a.run(1);
            b.run(1);
            continue;
        }
        // A committed keyframe on both before the call: pages come back clean while their fast
        // TLB entries stay live, so the unit's own stores are what marks them.
        with_arena(|| {
            for m in [&mut *a, &mut *b] {
                let ram = m.bus_mut().ram_mut();
                ram.begin_dirty_epoch().unwrap();
                ram.finish_dirty_epoch(true).unwrap();
            }
        });
        // B: the block entry, then the unit.
        let phys = b
            .turbo_unit_entry()
            .unwrap_or_else(|t| panic!("{seed}: entry at {pc:#x}: {t:?}"))
            .expect("a cached block");
        let frame = phys >> 12;
        let layout = b.turbo_layout(base).expect("the machine lies in the arena");
        let inputs = b.turbo_unit_inputs().expect("inline execution possible");
        let blocks = b.decoded_blocks_in_frame(frame);
        let refs: Vec<_> = blocks.iter().map(|x| &**x).collect();
        let (bud, hor) = (budget(rng), horizon(rng));
        // No compilable block here (the entry op has no transcription): the caller interprets,
        // exactly as after a call that retired nothing.
        let Some(unit) = compile_page(frame, &refs, &layout) else {
            tally.uncompiled_entries += 1;
            let block = blocks
                .iter()
                .find(|blk| blk.phys_start == phys)
                .unwrap()
                .clone();
            b.turbo_unit_resume(&block, 0);
            let phys_a = a
                .turbo_unit_entry()
                .expect("entry")
                .expect("a cached block");
            let block_a = a
                .decoded_blocks_in_frame(frame)
                .into_iter()
                .find(|blk| blk.phys_start == phys_a)
                .unwrap();
            a.turbo_unit_resume(&block_a, 0);
            let _ = assert_same(a, b, &format!("{seed}: uncompiled entry at {pc:#x}"));
            continue;
        };
        let mut u = instantiate(unit);
        let raw = u
            .run
            .call(
                &mut u.store,
                (
                    (pc & 0xFFF) as i32,
                    bud as i64,
                    hor as i64,
                    inputs.load_ctx as i64,
                    inputs.store_ctx as i64,
                    inputs.pmp_rev as i64,
                    inputs.fetch_ctx as i64,
                    0,
                    0,
                    0,
                ),
            )
            .expect("no trap");
        let exit = UnitExit::unpack(raw as u64);
        if std::env::var_os("PAGE_UNIT_DEBUG").is_some() {
            for (k, blk) in blocks.iter().enumerate() {
                eprintln!(
                    "block {k} at {:#x}: {:?}",
                    blk.phys_start,
                    blk.ops.iter().map(|o| o.instr).collect::<Vec<_>>()
                );
            }
            eprintln!(
                "offsets {:?} exit {exit:?} pc after {:#x}",
                u.unit.offsets,
                b.hart().regs.pc
            );
        }
        b.turbo_unit_wrote_registers();
        tally.calls += 1;
        if exit.retired > 0 && (CODE >> 12..(CODE >> 12) + 64).contains(&frame) {
            tally.pages_seen |= 1 << (frame - (CODE >> 12));
        }
        tally.retired += u64::from(exit.retired);
        tally.max_retired = tally.max_retired.max(u64::from(exit.retired));
        tally.exits[exit.status as usize] += 1;
        assert!(u64::from(exit.retired) <= bud, "{seed}: over budget");
        if exit.status != UNIT_BOUNDARY {
            assert!(usize::from(exit.block) < u.unit.offsets.len());
        }
        if exit.status == UNIT_CODE_WRITE {
            let frame = b.turbo_unit_exit_frame();
            if b.turbo_unit_code_write(frame) {
                tally.code_page_flushes += 1;
            }
        }
        // The caller's cursor after the call (what c3's turbo loop does): on an exit inside a
        // block, back on that op; when nothing retired, on the entry block's first op (its entry
        // is done).
        let block_at = |m: &Machine, phys: u64| {
            m.decoded_blocks_in_frame(phys >> 12)
                .into_iter()
                .find(|blk| blk.phys_start == phys)
                .expect("the entered block is cached")
        };
        if exit.status != UNIT_BOUNDARY {
            let block = &blocks[u.unit.sources[usize::from(exit.block)]];
            b.turbo_unit_resume(block, usize::from(exit.op));
        } else if exit.retired == 0 {
            let block = block_at(b, phys);
            b.turbo_unit_resume(&block, 0);
        }
        // A: the same instructions through the interpreter (or, if the unit retired nothing,
        // the same block entry).
        // The reference for that state: the interpreter retires the same instructions and, where
        // the unit has entered a block but run none of it, enters it the same way.
        if exit.retired != 0 {
            a.run(u64::from(exit.retired));
        }
        if exit.retired == 0 || (exit.status != UNIT_BOUNDARY && exit.op == 0) {
            let phys = a
                .turbo_unit_entry()
                .expect("entry")
                .expect("a cached block");
            let block = block_at(a, phys);
            a.turbo_unit_resume(&block, 0);
        }
        let at = format!(
            "{seed} call {} at {pc:#x} (exit {exit:?}, budget {bud}, horizon {hor})",
            tally.calls
        );
        tally.dirty_pages += assert_same(a, b, &at) as u64;
    }
    let _ = assert_same(a, b, &format!("{seed}: at the end"));
    // The dirty sets.
    a.bus_mut().ram_mut().begin_dirty_epoch().unwrap();
    b.bus_mut().ram_mut().begin_dirty_epoch().unwrap();
    for page in 0..a.bus_mut().ram().page_count() {
        assert_eq!(
            a.bus_mut().ram().pending_page(page).is_some(),
            b.bus_mut().ram().pending_page(page).is_some(),
            "{seed}: dirty bit of page {page}"
        );
    }
    tally
}

fn plenty(_: &mut Rng) -> u64 {
    1 << 40
}

// ── the tests ────────────────────────────────────────────────────────────────────────────────

fn plain() -> Features {
    Features {
        smc: false,
        sfence: false,
        slow: false,
    }
}

#[test]
fn generated_pages_match_the_interpreter_in_every_mode() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop to compile for
    }
    let mut total = Tally::default();
    for seed in 1..=60 {
        for mode in [Mode::Machine, Mode::Supervisor, Mode::SupervisorAlias] {
            let t = scenario(seed, mode, plain(), plenty, plenty);
            total.calls += t.calls;
            total.retired += t.retired;
            total.max_retired = total.max_retired.max(t.max_retired);
            total.dirty_pages += t.dirty_pages;
            for k in 0..3 {
                total.exits[k] += t.exits[k];
            }
        }
    }
    eprintln!("generated: {total:?}");
    // Units really ran whole loop iterations and more: at least one call stayed inside its page
    // across many blocks.
    assert!(total.calls > 100 && total.max_retired > 200, "{total:?}");
    // Stores marked pages, so the dirty-set comparison compared something.
    assert!(total.dirty_pages > 100, "{total:?}");
}

#[test]
fn bails_on_ops_it_does_not_compile_and_on_misaligned_accesses() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop to compile for
    }
    let mut bails = 0;
    for seed in 100..160 {
        let t = scenario(
            seed,
            Mode::Supervisor,
            Features {
                smc: false,
                sfence: false,
                slow: true,
            },
            plenty,
            plenty,
        );
        bails += t.exits[UNIT_BAIL as usize];
    }
    assert!(bails > 50, "bail exits exercised: {bails}");
}

#[test]
fn self_modifying_stores_leave_with_the_code_write_and_invalidate() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop to compile for
    }
    let mut writes = 0;
    let mut flushes = 0;
    for seed in 200..280 {
        let t = scenario(
            seed,
            Mode::Supervisor,
            Features {
                smc: true,
                sfence: false,
                slow: false,
            },
            plenty,
            plenty,
        );
        writes += t.exits[UNIT_CODE_WRITE as usize];
        flushes += t.code_page_flushes;
    }
    assert!(
        writes > 20 && flushes > 0,
        "code-write exits {writes}, page flushes {flushes}"
    );
}

#[test]
fn a_tlb_flush_between_entries_sends_accesses_back_to_the_interpreter() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop to compile for
    }
    let mut bails = 0;
    for seed in 300..360 {
        let t = scenario(
            seed,
            Mode::Supervisor,
            Features {
                smc: false,
                sfence: true,
                slow: false,
            },
            plenty,
            plenty,
        );
        bails += t.exits[UNIT_BAIL as usize];
    }
    assert!(bails > 20, "sfence bails and post-flush misses: {bails}");
}

#[test]
fn small_budgets_and_horizons_stop_at_block_boundaries() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop to compile for
    }
    let mut boundary = 0;
    for seed in 400..460 {
        let t = scenario(
            seed,
            Mode::Supervisor,
            Features {
                smc: true,
                sfence: false,
                slow: true,
            },
            |r: &mut Rng| 1 + r.below(40),
            |r: &mut Rng| if r.chance(50) { r.below(30) } else { 1 << 40 },
        );
        boundary += t.exits[UNIT_BOUNDARY as usize];
    }
    assert!(boundary > 100, "boundary exits: {boundary}");
}

// ── a recorded block set: compiled C ─────────────────────────────────────────────────────────

/// `fixtures/page_unit_c/work.bin`: gcc -O2 -march=rv64gc output (crc32, insertion sort, integer
/// formatting with div/rem, 128-bit multiply-high, a switch-dispatched stack machine, byte copies),
/// linked at `CODE` and spanning four pages, with `_start` calling `work(s1)` `s2` times and then
/// jumping to `s3`. Rebuilt by `fixtures/page_unit_c/build.sh`.
const WORK: &[u8] = include_bytes!("fixtures/page_unit_c/work.bin");
const WORK_ENTRY: &str = include_str!("fixtures/page_unit_c/work.entry");
const WORK_OUT: u64 = CODE + 0x5000;

#[test]
fn compiled_c_matches_the_interpreter() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop to compile for
    }
    let entry = u64::from_str_radix(WORK_ENTRY.trim(), 16).unwrap();
    assert!(CODE + WORK.len() as u64 <= WORK_OUT && entry == CODE);
    let mut total = Tally::default();
    for (seed, mode) in [
        (1, Mode::Machine),
        (2, Mode::Supervisor),
        (3, Mode::Supervisor),
    ] {
        let prog = Program {
            code: WORK.to_vec(),
            head: 0,
        };
        let make = || {
            let mut m = build(&prog, mode, seed, 0);
            m.load_blob(WORK_OUT, &j_type(0, 0).to_le_bytes()).unwrap();
            let r = &mut m.hart_mut().regs;
            r.write(2, DATA + 0x4000); // sp
            r.write(9, DATA); // s1: the buffer
            r.write(18, 3); // s2: calls
            r.write(19, WORK_OUT); // s3: where to go after
            r.write(20, DATA + 0x3000); // s4: the result slot
            m
        };
        let mut rng = Rng(seed * 7919 + 1);
        let t = drive(
            &mut make(),
            &mut make(),
            WORK_OUT,
            &format!("work.bin {mode:?}"),
            &mut rng,
            plenty,
            plenty,
        );
        total.calls += t.calls;
        total.retired += t.retired;
        total.max_retired = total.max_retired.max(t.max_retired);
        for k in 0..3 {
            total.exits[k] += t.exits[k];
        }
        total.pages_seen |= t.pages_seen;
        total.dirty_pages += t.dirty_pages;
    }
    eprintln!("compiled C: {total:?}");
    // Units ran in every code page of the program and retired most of its instructions.
    assert_eq!(total.pages_seen & 0xF, 0xF, "{total:?}");
    assert!(
        total.calls > 50 && total.retired > 100_000 && total.dirty_pages > 10,
        "{total:?}"
    );
}

// ── verifier attacks (E4-T40c2 verification, 2026-11-28) ─────────────────────────────────────
//
// Hand-assembled programs aimed at the paths the generated programs reach only by chance (or not
// at all): every M-extension corner operand pair checked against an independent i128 reference,
// x0 destinations, a block cut at the 128-op cap falling through to an in-page block, a block
// ending at the page edge (compressed ops last), `jalr` with rd == rs1, an odd immediate and a
// target out of the page, and the in-unit fetch re-validation failing because no fast fetch
// entry can exist (fast path disabled: tag mismatch; disabled after warm-up: stamp mismatch).

fn addi(rd: u32, rs1: u32, imm: i32) -> u32 {
    i_type(imm, rs1, 0, rd, 0x13)
}
fn jalr(rd: u32, rs1: u32, imm: i32) -> u32 {
    i_type(imm, rs1, 0, rd, 0x67)
}
fn auipc(rd: u32) -> u32 {
    (rd << 7) | 0x17
}
fn c_addi(rd: u16, imm: u16) -> u16 {
    ((imm >> 5) << 12) | (rd << 7) | ((imm & 0x1F) << 2) | 0b01
}

/// Machines A and B for `code` at `CODE` (entry at its first byte), with `setup` applied to both.
fn pair(
    code: Vec<u8>,
    mode: Mode,
    seed: u64,
    iterations: u64,
    setup: impl Fn(&mut Machine),
) -> (Box<Machine>, Box<Machine>) {
    let prog = Program { code, head: 0 };
    let make = || {
        let mut m = build(&prog, mode, seed, iterations);
        setup(&mut m);
        m
    };
    (make(), make())
}

fn delta_of(mode: Mode) -> u64 {
    if mode == Mode::SupervisorAlias {
        ALIAS_DELTA.wrapping_sub(DRAM)
    } else {
        0
    }
}

const M_RESULTS: u64 = DATA + 0x8000;
const M_VALUES: [u64; 14] = [
    0,
    1,
    u64::MAX,
    2,
    u64::MAX - 1,
    i64::MIN as u64,
    i64::MAX as u64,
    i32::MIN as i64 as u64,
    i32::MAX as u64,
    0xFFFF_FFFF,
    0x8000_0000,
    0x1_0000_0000,
    0xFFFF_FFFF_0000_0001,
    0x8000_0000_0000_0001,
];

/// The architectural results of the 13 M ops for (a, b), computed independently of the emulator.
fn m_reference(a: u64, b: u64) -> [u64; 13] {
    let sx = |v: u32| v as i32 as i64 as u64;
    let (sa, sb) = (a as i64, b as i64);
    let (wa, wb) = (a as u32, b as u32);
    let (swa, swb) = (wa as i32, wb as i32);
    [
        a.wrapping_mul(b),
        ((sa as i128 * sb as i128) >> 64) as u64,
        ((sa as i128 * b as i128) >> 64) as u64,
        ((a as u128 * b as u128) >> 64) as u64,
        if b == 0 {
            u64::MAX
        } else if sa == i64::MIN && sb == -1 {
            a
        } else {
            (sa / sb) as u64
        },
        a.checked_div(b).unwrap_or(u64::MAX),
        if b == 0 {
            a
        } else if sa == i64::MIN && sb == -1 {
            0
        } else {
            (sa % sb) as u64
        },
        if b == 0 { a } else { a % b },
        sx(wa.wrapping_mul(wb)),
        if wb == 0 {
            u64::MAX
        } else if swa == i32::MIN && swb == -1 {
            sx(wa)
        } else {
            sx((swa / swb) as u32)
        },
        wa.checked_div(wb).map_or(u64::MAX, sx),
        if wb == 0 {
            sx(wa)
        } else if swa == i32::MIN && swb == -1 {
            0
        } else {
            sx((swa % swb) as u32)
        },
        if wb == 0 { sx(wa) } else { sx(wa % wb) },
    ]
}

#[test]
fn verifier_m_extension_corner_pairs_and_x0_destinations() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop to compile for
    }
    // head: ld x1, 0(x20); ld x2, 8(x20); 13 M ops into x3..x15; four ops into x0;
    // sd x3..x15 -> 0..96(x21); x20 += 16; x21 += 104; loop; jalr x0, 0(x16) (out of the page).
    let mut a = Asm::default();
    a.w(i_type(0, 20, 3, 1, 0x03));
    a.w(i_type(8, 20, 3, 2, 0x03));
    for (k, f3) in (0..8).enumerate() {
        a.w(r_type(1, 2, 1, f3, 3 + k as u32, 0x33));
    }
    for (k, f3) in [0, 4, 5, 6, 7].into_iter().enumerate() {
        a.w(r_type(1, 2, 1, f3, 11 + k as u32, 0x3B));
    }
    a.w(r_type(1, 2, 1, 1, 0, 0x33)); // mulh x0
    a.w(r_type(1, 0, 1, 4, 0, 0x33)); // div x0, x1, x0
    a.w(i_type(0, 20, 2, 0, 0x03)); // lw x0, 0(x20): the access still happens (a hit)
    a.w(addi(0, 1, 5));
    for k in 0..13 {
        a.w(s_type(8 * k, 3 + k as u32, 21, 3));
    }
    a.w(addi(20, 20, 16));
    a.w(addi(21, 21, 104));
    a.w(addi(COUNTER, COUNTER, -1));
    let back = -a.here();
    a.w(b_type(back, 0, COUNTER, 1));
    a.w(jalr(0, 16, 0));
    let mut pairs = Vec::new();
    for &x in &M_VALUES {
        for &y in &M_VALUES {
            pairs.extend_from_slice(&x.to_le_bytes());
            pairs.extend_from_slice(&y.to_le_bytes());
        }
    }
    let n = (M_VALUES.len() * M_VALUES.len()) as u64;
    let mut total = Tally::default();
    for (seed, mode) in [
        (11, Mode::Machine),
        (12, Mode::Supervisor),
        (13, Mode::SupervisorAlias),
    ] {
        let delta = delta_of(mode);
        let (mut ma, mut mb) = pair(a.bytes.clone(), mode, seed, n, |m| {
            m.load_blob(DATA, &pairs).unwrap();
            let r = &mut m.hart_mut().regs;
            r.write(20, DATA.wrapping_add(delta));
            r.write(21, M_RESULTS.wrapping_add(delta));
            r.write(16, OUT.wrapping_add(delta));
        });
        let mut rng = Rng(seed);
        let t = drive(
            &mut ma,
            &mut mb,
            OUT.wrapping_add(delta),
            &format!("M corners {mode:?}"),
            &mut rng,
            plenty,
            plenty,
        );
        // B (the units) against the independent reference, not only against A.
        let ram_b = mb.bus_mut().ram().as_bytes().to_vec();
        for (i, chunk) in pairs.chunks(16).enumerate() {
            let x = u64::from_le_bytes(chunk[..8].try_into().unwrap());
            let y = u64::from_le_bytes(chunk[8..].try_into().unwrap());
            let at = (M_RESULTS - DRAM) as usize + 104 * i;
            let got: Vec<u64> = (0..13)
                .map(|k| u64::from_le_bytes(ram_b[at + 8 * k..at + 8 * k + 8].try_into().unwrap()))
                .collect();
            assert_eq!(
                got,
                m_reference(x, y),
                "{mode:?}: M results for ({x:#x}, {y:#x})"
            );
        }
        total.calls += t.calls;
        total.retired += t.retired;
        total.max_retired = total.max_retired.max(t.max_retired);
    }
    eprintln!("verifier M corners: {total:?}");
    // The units, not the interpreter, retired the bulk of the M ops.
    assert!(total.retired > 3 * n * 20, "{total:?}");
}

/// 200 straight-line ALU ops (a 128-op block, then a 72-op one), the loop branch, and an exit.
fn cap_program() -> Vec<u8> {
    let mut a = Asm::default();
    for i in 0..200u32 {
        a.w(addi(
            1 + i % 15,
            1 + (i * 7) % 15,
            (i as i32 * 37) % 2000 - 1000,
        ));
    }
    a.w(addi(COUNTER, COUNTER, -1));
    let back = -a.here();
    a.w(b_type(back, 0, COUNTER, 1));
    let out = (OUT - CODE) as i32 - a.here();
    a.w(j_type(out, 0));
    a.bytes
}

#[test]
fn verifier_op_cap_falls_through_inside_the_unit() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop to compile for
    }
    for (seed, mode) in [
        (21, Mode::Machine),
        (22, Mode::Supervisor),
        (23, Mode::SupervisorAlias),
    ] {
        let (mut a, mut b) = pair(cap_program(), mode, seed, 25, |_| {});
        let mut rng = Rng(seed);
        let t = drive(
            &mut a,
            &mut b,
            OUT.wrapping_add(delta_of(mode)),
            &format!("cap {mode:?}"),
            &mut rng,
            plenty,
            plenty,
        );
        // A call ran past the capped block into its in-page successor and around the loop.
        assert!(t.max_retired >= 2 * 202, "{mode:?}: {t:?}");
    }
}

#[test]
fn verifier_without_a_fast_fetch_entry_a_unit_never_enters_a_second_block() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop to compile for
    }
    // Fast path off from the start (the page's fetch entry tag never matches) and off after a
    // warm-up (the tag matches, the stamp is stale): every call stops after its entry block.
    for warm in [false, true] {
        for (seed, mode) in [(31, Mode::Machine), (32, Mode::Supervisor)] {
            let (mut a, mut b) = pair(cap_program(), mode, seed, 12, |m| {
                if warm {
                    m.run(700);
                }
                m.hart_mut().tlb.disable_fast_path();
            });
            let mut rng = Rng(seed);
            let t = drive(
                &mut a,
                &mut b,
                OUT.wrapping_add(delta_of(mode)),
                &format!("no fast fetch warm={warm} {mode:?}"),
                &mut rng,
                plenty,
                plenty,
            );
            assert!(
                t.calls > 10 && t.retired > 1000,
                "{mode:?} warm={warm}: {t:?}"
            );
            assert!(
                t.max_retired <= 128,
                "{mode:?} warm={warm}: entered a second block: {t:?}"
            );
        }
    }
}

#[test]
fn verifier_blocks_ending_at_the_page_edge() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop to compile for
    }
    // 0x000: j 0xF00. 0xF00: 63 addi; 0xFFC, 0xFFE: c.addi (the block ends at the edge, no
    // terminator). 0x1000 (next page): addi counter; bne back to 0xF00; j CODE + 0x5000.
    let mut a = Asm::default();
    a.w(j_type(0xF00, 0));
    a.bytes.resize(0xF00, 0);
    for i in 0..63u32 {
        a.w(addi(1 + i % 15, 1 + (i * 5) % 15, i as i32 * 11 - 300));
    }
    a.h(c_addi(1, 1));
    a.h(c_addi(2, 0x3F)); // imm -1
    assert_eq!(a.here(), 0x1000);
    a.w(addi(COUNTER, COUNTER, -1));
    let back = 0xF00 - a.here();
    a.w(b_type(back, 0, COUNTER, 1));
    let out = 0x5000 - a.here();
    a.w(j_type(out, 0));
    for (seed, mode) in [
        (41, Mode::Machine),
        (42, Mode::Supervisor),
        (43, Mode::SupervisorAlias),
    ] {
        let delta = delta_of(mode);
        let (mut ma, mut mb) = pair(a.bytes.clone(), mode, seed, 20, |m| {
            m.load_blob(CODE + 0x5000, &j_type(0, 0).to_le_bytes())
                .unwrap();
        });
        let mut rng = Rng(seed);
        let t = drive(
            &mut ma,
            &mut mb,
            (CODE + 0x5000).wrapping_add(delta),
            &format!("page edge {mode:?}"),
            &mut rng,
            plenty,
            plenty,
        );
        assert_eq!(t.pages_seen & 3, 3, "{mode:?}: {t:?}");
        assert!(t.max_retired >= 65, "{mode:?}: {t:?}");
    }
}

#[test]
fn verifier_jalr_link_order_odd_immediate_and_page_exit() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop to compile for
    }
    // 0x00: auipc x5; addi x5, x5, 0x30; jalr x5, 0(x5)        -- rd == rs1: jumps via the old x5
    // 0x0C: add x6, x6, x5                                     -- the link it left
    // 0x10: auipc x8; addi x8, x8, 0x0C; jalr x9, 1(x8)        -- odd immediate: target 0x1C
    // 0x1C: addi x7, x7, 3; add x6, x6, x9; addi counter; bne 0x00; jalr x0, 0(x10) (out)
    // 0x30: addi x7, x7, 1; jalr x0, 1(x5)                     -- return to 0x0C
    let mut a = Asm::default();
    a.w(auipc(5));
    a.w(addi(5, 5, 0x30));
    a.w(jalr(5, 5, 0));
    a.w(r_type(0, 5, 6, 0, 6, 0x33));
    a.w(auipc(8));
    a.w(addi(8, 8, 0x0C));
    a.w(jalr(9, 8, 1));
    assert_eq!(a.here(), 0x1C);
    a.w(addi(7, 7, 3));
    a.w(r_type(0, 9, 6, 0, 6, 0x33));
    a.w(addi(COUNTER, COUNTER, -1));
    let back = -a.here();
    a.w(b_type(back, 0, COUNTER, 1));
    a.w(jalr(0, 10, 0));
    assert_eq!(a.here(), 0x30);
    a.w(addi(7, 7, 1));
    a.w(jalr(0, 5, 1));
    for (seed, mode) in [
        (51, Mode::Machine),
        (52, Mode::Supervisor),
        (53, Mode::SupervisorAlias),
    ] {
        let delta = delta_of(mode);
        let (mut ma, mut mb) = pair(a.bytes.clone(), mode, seed, 40, |m| {
            m.hart_mut().regs.write(10, OUT.wrapping_add(delta));
        });
        let mut rng = Rng(seed);
        let t = drive(
            &mut ma,
            &mut mb,
            OUT.wrapping_add(delta),
            &format!("jalr {mode:?}"),
            &mut rng,
            plenty,
            plenty,
        );
        // Several loop iterations (each through three jalr/jal transfers) inside one call.
        assert!(t.max_retired >= 3 * 13, "{mode:?}: {t:?}");
        // x9 is the link of `jalr x9, 1(x8)`: CODE + 0x1C in this mapping.
        assert_eq!(
            mb.hart().regs.read(9),
            (CODE + 0x1C).wrapping_add(delta),
            "{mode:?}"
        );
    }
}

/// E4-T40c5: what a unit costs per compiled op on the recorded block set (compiled C, every page it
/// runs in): 178 bytes/op before units kept registers, translations and bookkeeping in locals.
#[test]
fn unit_code_size_on_the_recorded_block_set() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop to compile for
    }
    let prog = Program {
        code: WORK.to_vec(),
        head: 0,
    };
    let mut m = build(&prog, Mode::Supervisor, 2, 0);
    m.load_blob(WORK_OUT, &j_type(0, 0).to_le_bytes()).unwrap();
    {
        let r = &mut m.hart_mut().regs;
        r.write(2, DATA + 0x4000);
        r.write(9, DATA);
        r.write(18, 2);
        r.write(19, WORK_OUT);
        r.write(20, DATA + 0x3000);
    }
    while m.hart().regs.pc != WORK_OUT {
        m.run(10_000);
    }
    let layout = m.turbo_layout(arena_base()).expect("in the arena");
    let (mut bytes, mut ops, mut units) = (0usize, 0usize, 0usize);
    for k in 0..4u64 {
        let frame = (CODE >> 12) + k;
        let blocks = m.decoded_blocks_in_frame(frame);
        let refs: Vec<_> = blocks.iter().map(|b| &**b).collect();
        if let Some(unit) = compile_page(frame, &refs, &layout) {
            bytes += unit.wasm.len();
            ops += unit.compiled_ops;
            units += 1;
        }
    }
    let per_op = bytes as f64 / ops as f64;
    eprintln!("recorded block set: {units} units, {ops} ops, {bytes} bytes, {per_op:.1} bytes/op");
    assert_eq!(units, 4, "a unit for every code page");
    assert!(per_op < 120.0, "{per_op:.1} bytes per compiled op");
}

// ── E4-T40c9 verifier: AMO corner cases ──────────────────────────────────────────────────────

/// `amo<op>.{w,d} rd, rs2, (rs1)` with aq/rl bits `ordering`; `op` indexes the nine funct5s in
/// `AmoOp` order (swap, add, xor, and, or, min, max, minu, maxu).
fn amo(op: usize, dword: bool, rd: u32, rs1: u32, rs2: u32, ordering: u32) -> u32 {
    let funct5 = [0x01, 0x00, 0x04, 0x0C, 0x08, 0x10, 0x14, 0x18, 0x1C][op];
    (funct5 << 27)
        | (ordering << 25)
        | (rs2 << 20)
        | (rs1 << 15)
        | (if dword { 3 } else { 2 } << 12)
        | (rd << 7)
        | 0x2F
}
fn ld(rd: u32, rs1: u32, imm: i32) -> u32 {
    i_type(imm, rs1, 3, rd, 0x03)
}
fn sd(rs2: u32, rs1: u32, imm: i32) -> u32 {
    s_type(imm, rs2, rs1, 3)
}

/// The A-extension result written to memory, computed independently of the emulator: the word
/// forms on the low 32 bits with 32-bit comparisons.
fn amo_reference(op: usize, dword: bool, old: u64, rhs: u64) -> u64 {
    if dword {
        let (so, sr) = (old as i64, rhs as i64);
        match op {
            0 => rhs,
            1 => old.wrapping_add(rhs),
            2 => old ^ rhs,
            3 => old & rhs,
            4 => old | rhs,
            5 => so.min(sr) as u64,
            6 => so.max(sr) as u64,
            7 => old.min(rhs),
            _ => old.max(rhs),
        }
    } else {
        let (o, r) = (old as u32, rhs as u32);
        let (so, sr) = (o as i32, r as i32);
        u64::from(match op {
            0 => r,
            1 => o.wrapping_add(r),
            2 => o ^ r,
            3 => o & r,
            4 => o | r,
            5 => so.min(sr) as u32,
            6 => so.max(sr) as u32,
            7 => o.min(r),
            _ => o.max(r),
        })
    }
}

const AMO_RESULTS: u64 = DRAM + 0x4_0000;
const AMO_STRIDE: u64 = 352;
const AMO_VALUES: [u64; 11] = [
    0,
    1,
    u64::MAX,
    i32::MIN as i64 as u64,
    0x8000_0000,
    0x7FFF_FFFF,
    0xFFFF_FFFF,
    i64::MIN as u64,
    i64::MAX as u64,
    0x1_7FFF_FFFF,
    0xFFFF_FFFF_0000_0001,
];

#[test]
fn verifier_amo_corners_aliasing_and_code_page_writes() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop to compile for
    }
    // Per pair (x1 = old, x2 = rhs), slot k of the 18 (9 ops x W/D) at x21 + 16k: memory := x1,
    // amo x3, x2, (slot); [slot + 8] := x3. Then at x23 = x21 + 288: rd == rs2 (amoadd.w x4, x4),
    // rd == rs1 (amoswap.d x5, x2, (x5)), rd == x0 (amomaxu.w x0), rd == rs1 == rs2
    // (amoor.d x7, x7, (x7)), and an AMO into the code page's data area (a code-write exit with
    // rd = x8 already written).
    let mut a = Asm::default();
    a.w(ld(1, 20, 0));
    a.w(ld(2, 20, 8));
    for k in 0..18usize {
        a.w(addi(22, 21, 16 * k as i32));
        a.w(sd(1, 22, 0));
        a.w(amo(k % 9, k >= 9, 3, 22, 2, (k % 4) as u32));
        a.w(sd(3, 22, 8));
    }
    a.w(addi(23, 21, 288));
    a.w(addi(4, 2, 0));
    a.w(sd(1, 23, 0));
    a.w(amo(1, false, 4, 23, 4, 0));
    a.w(sd(4, 23, 8));
    a.w(addi(5, 23, 16));
    a.w(sd(1, 5, 0));
    a.w(amo(0, true, 5, 5, 2, 3));
    a.w(sd(5, 23, 24));
    a.w(addi(6, 23, 32));
    a.w(sd(1, 6, 0));
    a.w(amo(8, false, 0, 6, 2, 1));
    a.w(addi(7, 23, 48));
    a.w(sd(1, 7, 0));
    a.w(amo(4, true, 7, 7, 7, 2));
    a.w(sd(7, 23, 56));
    a.w(amo(1, false, 8, CODE_BASE, 2, 0));
    a.w(r_type(0, 8, 9, 0, 9, 0x33)); // add x9, x9, x8: the code-write AMO's rd is live
    a.w(addi(20, 20, 16));
    a.w(addi(21, 21, AMO_STRIDE as i32));
    a.w(addi(COUNTER, COUNTER, -1));
    let back = -a.here();
    a.w(b_type(back, 0, COUNTER, 1));
    a.w(jalr(0, 16, 0));
    assert!(a.here() < 0xE00);
    let mut pairs = Vec::new();
    for &x in &AMO_VALUES {
        for &y in &AMO_VALUES {
            pairs.extend_from_slice(&x.to_le_bytes());
            pairs.extend_from_slice(&y.to_le_bytes());
        }
    }
    let n = (AMO_VALUES.len() * AMO_VALUES.len()) as u64;
    let ops_per_iteration = (a.here() as u64 - 4) / 4;
    for (seed, mode) in [
        (61, Mode::Machine),
        (62, Mode::Supervisor),
        (63, Mode::SupervisorAlias),
    ] {
        let delta = delta_of(mode);
        let (mut ma, mut mb) = pair(a.bytes.clone(), mode, seed, n, |m| {
            m.load_blob(DATA, &pairs).unwrap();
            let r = &mut m.hart_mut().regs;
            r.write(20, DATA.wrapping_add(delta));
            r.write(21, AMO_RESULTS.wrapping_add(delta));
            r.write(16, OUT.wrapping_add(delta));
            r.write(CODE_BASE as u8, (CODE + 0xF00).wrapping_add(delta));
        });
        let mut rng = Rng(seed);
        let t = drive(
            &mut ma,
            &mut mb,
            OUT.wrapping_add(delta),
            &format!("AMO corners {mode:?}"),
            &mut rng,
            plenty,
            plenty,
        );
        eprintln!("verifier AMO corners {mode:?}: {t:?}");
        // B (the units) against the independent reference, not only against A.
        let ram_b = mb.bus_mut().ram().as_bytes().to_vec();
        let word = |at: u64| {
            let i = (at - DRAM) as usize;
            u64::from_le_bytes(ram_b[i..i + 8].try_into().unwrap())
        };
        let sx = |v: u64| v as u32 as i32 as i64 as u64;
        let merge = |old: u64, low: u64| (old & !0xFFFF_FFFF) | (low & 0xFFFF_FFFF);
        for (i, chunk) in pairs.chunks(16).enumerate() {
            let x = u64::from_le_bytes(chunk[..8].try_into().unwrap());
            let y = u64::from_le_bytes(chunk[8..].try_into().unwrap());
            let base = AMO_RESULTS + AMO_STRIDE * i as u64;
            for k in 0..18usize {
                let (op, dword) = (k % 9, k >= 9);
                let slot = base + 16 * k as u64;
                let new = amo_reference(op, dword, x, y);
                let (mem, rd) = if dword {
                    (new, x)
                } else {
                    (merge(x, new), sx(x))
                };
                let at = format!("{mode:?}: op {op} dword {dword} ({x:#x}, {y:#x})");
                assert_eq!(word(slot), mem, "{at}: memory");
                assert_eq!(word(slot + 8), rd, "{at}: rd");
            }
            let s = base + 288;
            let at = format!("{mode:?}: aliasing ({x:#x}, {y:#x})");
            assert_eq!(word(s), merge(x, amo_reference(1, false, x, y)), "{at}");
            assert_eq!(word(s + 8), sx(x), "{at}: rd == rs2");
            assert_eq!(word(s + 16), y, "{at}");
            assert_eq!(word(s + 24), x, "{at}: rd == rs1");
            assert_eq!(
                word(s + 32),
                merge(x, amo_reference(8, false, x, y)),
                "{at}"
            );
            assert_eq!(word(s + 40), 0, "{at}: rd == x0 stores nothing else");
            let addr = (s + 48).wrapping_add(delta);
            assert_eq!(word(s + 48), x | addr, "{at}: rd == rs1 == rs2");
            assert_eq!(word(s + 56), x, "{at}: rd == rs1 == rs2");
        }
        // The AMO ops were compiled: a bail is only a first touch of a page (the loop body is one
        // block, so the interpreter then runs the rest of that iteration, its code-page AMO
        // included); every other iteration's code-page AMO left the unit with a code write.
        assert!(
            t.exits[UNIT_CODE_WRITE as usize] + t.exits[UNIT_BAIL as usize] >= n,
            "{mode:?}: {t:?}"
        );
        assert!(t.code_page_flushes > n / 2, "{mode:?}: {t:?}");
        assert!(t.exits[UNIT_BAIL as usize] < 40, "{mode:?}: {t:?}");
        assert!(
            t.retired > n * ops_per_iteration * 9 / 10,
            "{mode:?}: {t:?}"
        );
    }
}

#[test]
fn verifier_amo_store_entry_miss_and_misaligned_bail() {
    if !wasm_vm_core::turbo_jit::COMPILED_TIER {
        return; // core built as zicsr-stub: no turbo loop to compile for
    }
    // 0x00: ld x11, 0(x25)                 -- a fresh page: its load entry only
    // 0x04: beq x0, x0, 0x08               -- a block boundary
    // 0x08: amoadd.d x12, x2, (x25)        -- no store entry yet: the unit bails, the interpreter walks
    //       sd x12, 8(x25); x25 += 4096; loop
    // then: addi x26, x20, 4; amoxor.d x13, x2, (x26)  -- misaligned: bail, StoreAddrMisaligned
    let mut a = Asm::default();
    a.w(ld(11, 25, 0));
    a.w(b_type(4, 0, 0, 0));
    a.w(amo(1, true, 12, 25, 2, 0));
    a.w(sd(12, 25, 8));
    a.w(addi(25, 25, 2047));
    a.w(addi(25, 25, 2047));
    a.w(addi(25, 25, 2));
    a.w(addi(COUNTER, COUNTER, -1));
    let back = -a.here();
    a.w(b_type(back, 0, COUNTER, 1));
    a.w(addi(26, 20, 4));
    a.w(addi(14, 14, 1));
    a.w(amo(2, true, 13, 26, 2, 0));
    a.w(jalr(0, 16, 0));
    for (seed, mode) in [
        (71, Mode::Machine),
        (72, Mode::Supervisor),
        (73, Mode::SupervisorAlias),
    ] {
        let delta = delta_of(mode);
        let (mut ma, mut mb) = pair(a.bytes.clone(), mode, seed, 16, |m| {
            let r = &mut m.hart_mut().regs;
            r.write(25, (DRAM + 0x5_0000).wrapping_add(delta));
            r.write(16, OUT.wrapping_add(delta));
        });
        let mut rng = Rng(seed);
        let t = drive(
            &mut ma,
            &mut mb,
            OUT.wrapping_add(delta),
            &format!("AMO bails {mode:?}"),
            &mut rng,
            plenty,
            plenty,
        );
        eprintln!("verifier AMO bails {mode:?}: {t:?}");
        assert_eq!(
            mb.hart().regs.pc,
            TRAP,
            "{mode:?}: the misaligned AMO traps"
        );
        assert_eq!(mb.hart().csr.mcause, 6, "{mode:?}: StoreAddrMisaligned");
        assert_eq!(ma.hart().csr.mcause, 6, "{mode:?}");
        assert_eq!(mb.hart().regs.read(13), ma.hart().regs.read(13));
        // A bail per fresh page (the store-entry miss) and the misaligned AMO.
        assert!(t.exits[UNIT_BAIL as usize] >= 16, "{mode:?}: {t:?}");
    }
}
